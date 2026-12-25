//! Shared Jev client and operating-system credential storage.
use anyhow::{Result, anyhow, bail};
use base64::Engine;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

pub const API_URL: &str = "https://api.typesafe.ai/v1/systemone";
pub const MODEL: &str = "jev-latest";
pub const KEY_SERVICE: &str = "typesafe-jev";
pub const KEY_ACCOUNT: &str = "JEV_API_KEY";
pub const USER_AGENT: &str = "jev-client/1.0 (+https://typesafe.ai)";

pub fn home() -> PathBuf {
    std::env::home_dir()
        .filter(|p| p.is_absolute())
        .unwrap_or_default()
}

/// Configuration belongs to the caller so tests never need the user's keychain.
#[derive(Clone)]
pub struct Store {
    pub key_dir: PathBuf,
    pub env_files: Vec<PathBuf>,
    system: bool,
}
impl Default for Store {
    fn default() -> Self {
        let root = crate::process::plugin_root("META_PLUGIN_ROOT");
        let mut env_files = Vec::new();
        if let Some(root) = root {
            env_files.push(root.join("skills/.env"));
        }
        if home().is_absolute() {
            env_files.push(home().join("workspace/.env"));
        }
        Self {
            key_dir: if cfg!(windows) {
                std::env::var_os("APPDATA")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .unwrap_or_else(|| home().join(".config"))
            } else {
                home().join(".config")
            },
            env_files,
            system: true,
        }
    }
}
impl Store {
    pub fn file_only(path: impl AsRef<Path>) -> Self {
        Self {
            key_dir: path.as_ref().into(),
            env_files: vec![],
            system: false,
        }
    }
    fn mac(&self) -> bool {
        self.system && cfg!(target_os = "macos") && Path::new("/usr/bin/security").exists()
    }
    fn file(&self, service: &str) -> Result<PathBuf> {
        anyhow::ensure!(
            self.key_dir.is_absolute(),
            "키를 저장할 홈 폴더를 찾지 못했습니다"
        );
        Ok(self.key_dir.join(service).join("key"))
    }
    pub fn stored_secret(&self, service: &str, account: &str) -> Result<(Option<String>, String)> {
        if self.mac()
            && let Ok(out) = command_timeout(
                crate::process::command("/usr/bin/security")?.args([
                    "find-generic-password",
                    "-s",
                    service,
                    "-a",
                    account,
                    "-w",
                ]),
                None,
                Duration::from_secs(15),
            )
        {
            let value = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if out.status.success() && !value.is_empty() {
                return Ok((Some(value), format!("macOS 키체인 서비스 {service}")));
            }
        }
        if self.system
            && let Some(value) = win_read(&format!("{service}/{account}"))
        {
            return Ok((
                Some(value),
                format!("Windows 자격 증명 관리자 {service}/{account}"),
            ));
        }
        let file = self.file(service)?;
        if file.exists() {
            let value = fs::read_to_string(&file)?.trim().to_owned();
            if !value.is_empty() {
                return Ok((Some(value), file.display().to_string()));
            }
        }
        Ok((None, String::new()))
    }
    pub fn save_secret(&self, service: &str, account: &str, value: &str) -> Result<String> {
        let value = valid_key(value)?;
        if self.mac() {
            let line = format!(
                "add-generic-password -U -s {} -a {} -T /usr/bin/security -w {}\n",
                quote(service),
                quote(account),
                quote(&value)
            );
            if command_timeout(
                crate::process::command("/usr/bin/security")?.arg("-i"),
                Some(line.as_bytes()),
                Duration::from_secs(30),
            )
            .is_ok_and(|o| o.status.success())
                && self.stored_secret(service, account)?.0.as_deref() == Some(&value)
            {
                return Ok(format!("macOS 키체인 서비스 {service}"));
            }
        }
        if self.system && win_write(&format!("{service}/{account}"), account, &value) {
            return Ok(format!("Windows 자격 증명 관리자 {service}/{account}"));
        }
        let file = self.file(service)?;
        fs::create_dir_all(file.parent().unwrap())?;
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut f = options.open(&file)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            f.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        writeln!(f, "{value}")?;
        Ok(file.display().to_string())
    }
    pub fn forget_secret(&self, service: &str, account: &str) -> Result<Vec<String>> {
        let mut gone = vec![];
        if self.mac()
            && command_timeout(
                crate::process::command("/usr/bin/security")?.args([
                    "delete-generic-password",
                    "-s",
                    service,
                    "-a",
                    account,
                ]),
                None,
                Duration::from_secs(30),
            )
            .is_ok_and(|o| o.status.success())
        {
            gone.push(format!("macOS 키체인 서비스 {service}"));
        }
        if self.system && win_delete(&format!("{service}/{account}")) {
            gone.push(format!("Windows 자격 증명 관리자 {service}/{account}"));
        }
        let file = self.file(service)?;
        if file.exists() {
            fs::remove_file(&file)?;
            gone.push(file.display().to_string());
        }
        Ok(gone)
    }
    pub fn load_secret(
        &self,
        service: &str,
        account: &str,
        env_name: &str,
    ) -> Result<(Option<String>, String)> {
        if let Ok(value) = std::env::var(env_name) {
            let value = value.trim();
            if !value.is_empty() {
                return Ok((Some(value.into()), format!("환경변수 {env_name}")));
            }
        }
        let stored = self.stored_secret(service, account)?;
        if stored.0.is_some() {
            return Ok(stored);
        }
        for file in &self.env_files {
            if file.exists() {
                for line in String::from_utf8_lossy(&fs::read(file)?).lines() {
                    let line = line.trim();
                    if let Some(value) = line.strip_prefix(&format!("{env_name}=")) {
                        return Ok((
                            Some(value.trim().trim_matches(['\'', '"']).into()),
                            file.display().to_string(),
                        ));
                    }
                }
            }
        }
        Ok((None, String::new()))
    }
}

pub(crate) fn command_timeout(
    command: &mut Command,
    input: Option<&[u8]>,
    timeout: Duration,
) -> Result<std::process::Output> {
    command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;
    if let Some(input) = input
        && let Some(mut stdin) = child.stdin.take()
    {
        stdin.write_all(input)?;
    }
    let start = std::time::Instant::now();
    loop {
        if child.try_wait()?.is_some() {
            return Ok(child.wait_with_output()?);
        }
        if start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            bail!("명령 실행 시간 초과");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}
pub fn valid_key(raw: &str) -> Result<String> {
    let key = raw.trim();
    if key.is_empty() {
        bail!("JEV_API_KEY 가 비어 있다");
    }
    if !key.bytes().all(|b| (32..=126).contains(&b)) {
        bail!(
            "JEV_API_KEY 에 헤더로 쓸 수 없는 문자가 있다(길이 {}). 붙여넣기 중 개행·공백이 끼었는지 확인하라 — 값은 로그에 싣지 않는다",
            key.chars().count()
        );
    }
    Ok(key.into())
}
pub fn scrub(message: &str, key: &str) -> String {
    if key.is_empty() {
        return message.into();
    }
    let mut out = message.replace(key, "<JEV_API_KEY>");
    let chars: Vec<_> = key.chars().collect();
    for chunk in [
        chars.iter().take(12).collect::<String>(),
        chars
            .iter()
            .skip(chars.len().saturating_sub(12))
            .collect::<String>(),
    ] {
        if chunk.chars().count() >= 8 {
            out = out.replace(&chunk, "<JEV_API_KEY>");
        }
    }
    out
}
fn defang(value: &Value) -> Value {
    match value {
        Value::String(s) => Value::String(s.replace('/', "∕").replace("${", "$ {")),
        Value::Array(xs) => Value::Array(xs.iter().map(defang).collect()),
        Value::Object(xs) => {
            Value::Object(xs.iter().map(|(k, v)| (k.clone(), defang(v))).collect())
        }
        _ => value.clone(),
    }
}

pub struct AskOptions<'a> {
    pub endpoint: &'a str,
    pub api_key: &'a str,
    pub model: &'a str,
    pub timeout_s: u64,
    pub assets: Option<&'a Value>,
    pub backoff: Duration,
}
impl<'a> AskOptions<'a> {
    pub fn new(api_key: &'a str, timeout_s: u64) -> Self {
        Self {
            endpoint: API_URL,
            api_key,
            model: MODEL,
            timeout_s,
            assets: None,
            backoff: Duration::from_millis(1500),
        }
    }
}
pub struct Answer {
    pub answers: Value,
    pub usage: Value,
}
pub fn ask(state: &Value, questions: &Value, timeout_s: u64) -> Result<Value> {
    let plugin = crate::process::plugin_root("META_PLUGIN_ROOT")
        .and_then(|root| fs::read(root.join(".claude-plugin/plugin.json")).ok())
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|value| value["name"].as_str().map(str::to_owned));
    ask_for(plugin.as_deref().unwrap_or(""), state, questions, timeout_s)
}
/// Callers may supply their executable name to keep setup guidance reusable.
pub fn ask_for(plugin: &str, state: &Value, questions: &Value, timeout_s: u64) -> Result<Value> {
    if questions.as_object().is_none_or(|q| q.is_empty()) {
        return Ok(json!({}));
    }
    let (key, _) = Store::default().load_secret(KEY_SERVICE, KEY_ACCOUNT, "JEV_API_KEY")?;
    let key = key.ok_or_else(|| missing_key_error(plugin))?;
    Ok(ask_with(state, questions, &AskOptions::new(&key, timeout_s))?.answers)
}

fn missing_key_error(plugin: &str) -> anyhow::Error {
    let command = if plugin.is_empty() {
        "플러그인의 setup 명령".into()
    } else {
        format!("`{plugin} setup`")
    };
    anyhow!("JEV_API_KEY 없음 — {command} 로 저장하거나 환경변수 JEV_API_KEY 를 주세요")
}
pub fn ask_with(state: &Value, questions: &Value, options: &AskOptions<'_>) -> Result<Answer> {
    if questions.as_object().is_none_or(|q| q.is_empty()) {
        return Ok(Answer {
            answers: json!({}),
            usage: json!({}),
        });
    }
    let key = valid_key(options.api_key)?;
    let endpoint = ureq::http::Uri::try_from(options.endpoint)?;
    let loopback = endpoint
        .host()
        .is_some_and(|h| matches!(h, "localhost" | "127.0.0.1" | "[::1]" | "::1"));
    if endpoint.scheme_str() != Some("https")
        && !(endpoint.scheme_str() == Some("http") && loopback)
    {
        bail!("Jev 주소는 HTTPS 또는 로컬 시험 서버여야 합니다");
    }
    let config = ureq::Agent::config_builder()
        .tls_config(tls_config())
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(options.timeout_s)))
        .build();
    let agent: ureq::Agent = config.into();
    let mut state = state.clone();
    let mut defanged = false;
    let mut last = String::new();
    for attempt in 0..3 {
        let mut body = json!({"state":state,"model":options.model,"questions":questions});
        if let Some(assets) = options
            .assets
            .filter(|a| a.as_object().is_some_and(|o| !o.is_empty()))
        {
            body["assets"] = assets.clone();
        }
        let encoded = python_json(&body);
        let mut request = agent
            .post(options.endpoint)
            .header("Authorization", format!("Bearer {key}"))
            .header("Content-Type", "application/json")
            .header("User-Agent", USER_AGENT);
        if body.get("assets").is_some() {
            request = request.header("TypeSafe-Danger-Zone-Images", "true");
        }
        let result = request.send(encoded.as_bytes());
        let mut retry = true;
        match result {
            Ok(mut response) => {
                let status = response.status().as_u16();
                match response.body_mut().read_to_vec() {
                    Ok(bytes) if (200..300).contains(&status) => {
                        match serde_json::from_slice::<Value>(&bytes) {
                            Ok(payload) => {
                                let mut usage = payload
                                    .get("usage")
                                    .filter(|v| v.is_object())
                                    .cloned()
                                    .unwrap_or_else(|| json!({}));
                                if let Some(model) = payload.get("model").filter(|v| !v.is_null()) {
                                    usage["model"] = model.clone();
                                }
                                return Ok(Answer {
                                    answers: payload
                                        .get("answers")
                                        .filter(|v| truthy(v))
                                        .cloned()
                                        .unwrap_or_else(|| json!({})),
                                    usage,
                                });
                            }
                            Err(error) => last = scrub(&format!("JSONDecodeError: {error}"), &key),
                        }
                    }
                    Ok(bytes) => {
                        let detail = String::from_utf8_lossy(&bytes)
                            .chars()
                            .take(400)
                            .collect::<String>();
                        if status == 403 && detail.trim_start().starts_with('<') && !defanged {
                            defanged = true;
                            state = defang(&state);
                            continue;
                        }
                        last = scrub(&format!("HTTP {status}: {detail}"), &key);
                        retry = matches!(status, 429 | 529);
                    }
                    Err(error) => last = scrub(&format!("Error: {error}"), &key),
                }
            }
            Err(error) => last = scrub(&format!("URLError: {error}"), &key),
        }
        if !retry || attempt == 2 {
            bail!("{last}");
        }
        std::thread::sleep(options.backoff * (1 << attempt));
    }
    bail!(
        "{}",
        if last.is_empty() {
            "알 수 없는 실패"
        } else {
            &last
        }
    )
}

// Use the established ring provider for supported cross-compilation targets.
#[allow(deprecated)]
pub(crate) fn tls_config() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .build()
}
/// Match json.dumps(..., ensure_ascii=False), including separators, for request parity.
pub fn python_json(value: &Value) -> String {
    match value {
        Value::Array(xs) => format!(
            "[{}]",
            xs.iter().map(python_json).collect::<Vec<_>>().join(", ")
        ),
        Value::Object(xs) => format!(
            "{{{}}}",
            xs.iter()
                .map(|(k, v)| format!("{}: {}", serde_json::to_string(k).unwrap(), python_json(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => value.to_string(),
    }
}
pub fn noul(instructions: &str) -> Value {
    json!({"type":"noul","instructions":instructions})
}
pub fn choice(instructions: &str, criteria: Value) -> Value {
    assert!(
        criteria.as_object().is_some_and(|c| c.len() >= 2),
        "choice criteria 는 옵션 2개 이상의 dict {{이름: 설명}}"
    );
    json!({"type":"choice","instructions":instructions,"criteria":criteria})
}
pub fn score(instructions: &str, criteria: Value) -> Value {
    assert!(
        criteria
            .as_array()
            .is_some_and(|c| (2..=10).contains(&c.len())),
        "score criteria 는 낮은→높은 순서의 list, 2~10단계"
    );
    json!({"type":"score","instructions":instructions,"criteria":criteria})
}
pub fn box_question(instructions: &str) -> Value {
    json!({"type":"box","instructions":instructions})
}
pub fn image_asset(data: &[u8], fmt: &str) -> Result<Value> {
    if !matches!(fmt, "png" | "jpg") {
        bail!("image_asset 형식은 png | jpg");
    }
    Ok(
        json!({"type":"image","format":fmt,"data_base64":base64::engine::general_purpose::STANDARD.encode(data)}),
    )
}
fn float(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse().ok()))
        .or_else(|| value.as_bool().map(|v| if v { 1. } else { 0. }))
}
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(value) => value.as_f64() != Some(0.),
        Value::String(value) => !value.is_empty(),
        Value::Array(value) => !value.is_empty(),
        Value::Object(value) => !value.is_empty(),
    }
}
fn confidence(value: &Value) -> Option<f64> {
    if truthy(value) {
        float(value)
    } else {
        Some(0.)
    }
}
pub fn noul_of(answers: &Value, key: &str) -> Option<f64> {
    let a = answers.get(key)?;
    if a["type"] != "noul" {
        return None;
    }
    float(&a["noul"])
}
pub fn choice_of(answers: &Value, key: &str) -> (Option<String>, f64) {
    let a = &answers[key];
    if a["type"] != "choice" || a.get("choice").is_none() {
        return (None, 0.);
    }
    let confidence = confidence(&a["confidence"]);
    match confidence {
        Some(c) => {
            (
                Some(a["choice"].as_str().map(str::to_owned).unwrap_or_else(
                    || match &a["choice"] {
                        Value::Null => "None".into(),
                        Value::Bool(true) => "True".into(),
                        Value::Bool(false) => "False".into(),
                        v => v.to_string(),
                    },
                )),
                c,
            )
        }
        None => (None, 0.),
    }
}
pub fn score_of(answers: &Value, key: &str) -> (Option<f64>, f64) {
    let a = &answers[key];
    if a["type"] != "score" {
        return (None, 0.);
    }
    match (float(&a["score"]), confidence(&a["confidence"])) {
        (Some(s), Some(c)) => (Some(s), c),
        _ => (None, 0.),
    }
}
pub fn box_of(answers: &Value, key: &str) -> (Option<Value>, f64) {
    let a = &answers[key];
    if a["type"] != "box" || !a["box"].is_object() {
        return (None, 0.);
    }
    let mut b = json!({});
    for k in ["top", "bottom", "left", "right"] {
        match float(&a["box"][k]) {
            Some(v) => b[k] = json!(v),
            None => return (None, 0.),
        }
    }
    let c = match confidence(&a["confidence"]) {
        Some(v) => v,
        None => return (None, 0.),
    };
    (Some(b), c)
}

#[cfg(not(windows))]
fn win_read(_: &str) -> Option<String> {
    None
}
#[cfg(not(windows))]
fn win_write(_: &str, _: &str, _: &str) -> bool {
    false
}
#[cfg(not(windows))]
fn win_delete(_: &str) -> bool {
    false
}
#[cfg(windows)]
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}
#[cfg(any(windows, test))]
fn decode_credential(bytes: &[u8]) -> Option<String> {
    let units: Vec<_> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes)
        .collect();
    let value = String::from_utf16_lossy(&units).trim().to_owned();
    (!value.is_empty()).then_some(value)
}
#[cfg(windows)]
fn win_read(target: &str) -> Option<String> {
    use windows_sys::Win32::Security::Credentials::*;
    let target = wide(target);
    let mut credential = std::ptr::null_mut();
    unsafe {
        if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential) == 0 {
            return None;
        }
        let c = &*credential;
        if c.CredentialBlobSize == 0 || c.CredentialBlob.is_null() {
            CredFree(credential.cast());
            return None;
        }
        let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
        let value = decode_credential(bytes);
        CredFree(credential.cast());
        value
    }
}
#[cfg(windows)]
fn win_write(target: &str, account: &str, value: &str) -> bool {
    use windows_sys::Win32::Security::Credentials::*;
    let target_w = wide(target);
    let account = wide(account);
    let mut blob: Vec<u8> = value.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut c: CREDENTIALW = unsafe { std::mem::zeroed() };
    c.Type = CRED_TYPE_GENERIC;
    c.TargetName = target_w.as_ptr().cast_mut();
    c.UserName = account.as_ptr().cast_mut();
    c.CredentialBlobSize = blob.len() as u32;
    c.CredentialBlob = blob.as_mut_ptr();
    c.Persist = CRED_PERSIST_LOCAL_MACHINE;
    (unsafe { CredWriteW(&c, 0) != 0 }) && win_read(target).as_deref() == Some(value)
}
#[cfg(windows)]
fn win_delete(target: &str) -> bool {
    use windows_sys::Win32::Security::Credentials::*;
    let target = wide(target);
    unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) != 0 }
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_credential_uses_complete_little_endian_pairs() {
        let mut bytes: Vec<_> = "  시험-123  "
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(
            super::decode_credential(&bytes).as_deref(),
            Some("시험-123")
        );
        bytes.push(1);
        assert_eq!(
            super::decode_credential(&bytes).as_deref(),
            Some("시험-123")
        );
        assert_eq!(super::decode_credential(&[32, 0]), None);
        assert_eq!(super::decode_credential(&[]), None);
    }
    #[test]
    fn setup_guidance_uses_configured_plugin() {
        assert!(
            super::missing_key_error("meta-motion")
                .to_string()
                .contains("`meta-motion setup`")
        );
        assert!(
            !super::missing_key_error("meta-motion")
                .to_string()
                .contains("meta-slide")
        );
    }
}
