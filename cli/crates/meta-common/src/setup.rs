//! Interactive setup shared by meta-slide and meta-motion.
use crate::jev::{self, Store};
use anyhow::{Result, bail};
use serde_json::json;
use std::{io::IsTerminal, time::Duration};

struct Key {
    name: &'static str,
    label: &'static str,
    service: &'static str,
    account: &'static str,
    url: &'static str,
    required: bool,
}
const KEYS: [Key; 2] = [
    Key {
        name: "jev",
        label: "Jev(TypeSafe) API 키",
        service: jev::KEY_SERVICE,
        account: jev::KEY_ACCOUNT,
        url: "https://typesafe.ai",
        required: true,
    },
    Key {
        name: "fish",
        label: "Fish Audio API 키(내레이션)",
        service: "fish-audio",
        account: "FISH_AUDIO_API_KEY",
        url: "https://fish.audio",
        required: false,
    },
];
pub fn plugin_keys(plugin: &str) -> Vec<&'static str> {
    if plugin == "meta-motion" {
        vec!["jev", "fish"]
    } else {
        vec!["jev"]
    }
}
fn ask_value(label: &str, optional: bool, plugin: &str) -> Result<String> {
    let msg = format!(
        "{label}{}",
        if optional {
            " — 없으면 비워 두세요"
        } else {
            ""
        }
    );
    if std::io::stdin().is_terminal() {
        return Ok(rpassword::prompt_password(format!(
            "{msg}(입력은 화면에 안 보입니다): "
        ))?);
    }
    if std::env::var_os("SSH_CONNECTION").is_some() || std::env::var_os("SSH_TTY").is_some() {
        bail!(
            "✗ SSH 로 붙어 있어 입력 창을 띄울 수 없습니다(창이 원격 컴퓨터 화면에 뜹니다).\n  SSH 터미널에서 직접 실행하세요: {plugin} setup"
        );
    }
    let output = if cfg!(target_os = "macos") {
        let script = format!(
            "display dialog \"{msg}를 넣어 주세요. 이 PC 에만 저장됩니다.\" default answer \"\" with hidden answer with title \"meta-slide · meta-motion\" buttons {{\"취소\", \"확인\"}} default button \"확인\" cancel button \"취소\"\ntext returned of result"
        );
        jev::command_timeout(
            crate::process::command("/usr/bin/osascript")?.args(["-e", &script]),
            None,
            Duration::from_secs(600),
        )?
    } else if cfg!(windows) {
        let script = format!(
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8;$c=Get-Credential -UserName 'API_KEY' -Message '{msg}';if(-not $c){{exit 1}};[Console]::Out.Write($c.GetNetworkCredential().Password)"
        );
        jev::command_timeout(
            crate::process::command("powershell.exe")?.args(["-NoProfile", "-Command", &script]),
            None,
            Duration::from_secs(600),
        )?
    } else {
        bail!("✗ 입력 창을 띄울 수 없습니다. 터미널에서 직접 실행하세요: {plugin} setup");
    };
    if !output.status.success() {
        bail!("✗ 입력을 취소했습니다");
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .trim_end_matches('\n')
        .into())
}
fn verify(key: &Key, value: &str) -> (bool, String) {
    if key.name == "jev" {
        match jev::ask_with(
            &json!("확인용 문장: 하늘은 파랗다."),
            &json!({"ok":jev::noul("이 문장은 한국어인가?")}),
            &jev::AskOptions::new(value, 60),
        ) {
            Ok(_) => (true, String::new()),
            Err(error) => (false, error.to_string().chars().take(200).collect()),
        }
    } else {
        let config = ureq::Agent::config_builder()
            .tls_config(jev::tls_config())
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(20)))
            .build();
        let agent: ureq::Agent = config.into();
        match agent
            .get("https://api.fish.audio/wallet/self/api-credit")
            .header("Authorization", format!("Bearer {value}"))
            .call()
        {
            Ok(mut response) => {
                let status = response.status().as_u16();
                if (200..300).contains(&status) {
                    match response.body_mut().read_to_string().ok().and_then(|s| {
                        serde_json::from_str::<serde_json::Value>(if s.is_empty() {
                            "{}"
                        } else {
                            &s
                        })
                        .ok()
                    }) {
                        Some(body) => (
                            true,
                            body.get("credit")
                                .map(|v| format!("API 크레딧 {v}"))
                                .unwrap_or_default(),
                        ),
                        None => (false, "Fish Audio 연결 실패: ValueError".into()),
                    }
                } else {
                    (
                        false,
                        format!(
                            "Fish Audio {status}{}",
                            if matches!(status, 401 | 403) {
                                " — 키가 틀렸거나 만료"
                            } else {
                                ""
                            }
                        ),
                    )
                }
            }
            Err(_) => (false, "Fish Audio 연결 실패: URLError".into()),
        }
    }
}
fn setup_one(store: &Store, key: &Key, force: bool, plugin: &str) -> Result<bool> {
    let (existing, source) = store.load_secret(key.service, key.account, key.account)?;
    if let Some(value) = existing.filter(|_| !force) {
        let (ok, note) = verify(key, &value);
        if ok {
            println!(
                "✓ {} — 이미 설정돼 있습니다({source}) · 확인 통과{}",
                key.label,
                if note.is_empty() {
                    String::new()
                } else {
                    format!(" · {note}")
                }
            );
            return Ok(true);
        }
        println!(
            "△ {} — 있지만 확인 실패({source}): {note}\n  바꾸려면 {plugin} setup --force --only {}",
            key.label, key.name
        );
        return Ok(false);
    }
    let value = ask_value(key.label, !key.required, plugin)?
        .trim()
        .to_owned();
    if value.is_empty() {
        println!(
            "- {} — 건너뜀{}",
            key.label,
            if key.required {
                String::new()
            } else {
                format!(" (내레이션 없이 쓰거나 나중에 --only {})", key.name)
            }
        );
        return Ok(!key.required);
    }
    if let Err(error) = jev::valid_key(&value) {
        println!(
            "✗ {} — 저장하지 않았습니다: {}",
            key.label,
            error.to_string().replace("JEV_API_KEY", key.account)
        );
        return Ok(false);
    }
    let (ok, note) = verify(key, &value);
    if !ok {
        println!(
            "✗ {} — 저장하지 않았습니다(확인 실패: {note}) · 발급 {}",
            key.label, key.url
        );
        return Ok(false);
    }
    println!(
        "✓ {} — 저장했습니다({}) · 확인 통과{}",
        key.label,
        store.save_secret(key.service, key.account, &value)?,
        if note.is_empty() {
            String::new()
        } else {
            format!(" · {note}")
        }
    );
    Ok(true)
}
pub fn run_code(plugin: &str, args: &[String]) -> Result<i32> {
    run_with_store(plugin, args, &Store::default())
}
pub fn run_with_store(plugin: &str, args: &[String], store: &Store) -> Result<i32> {
    let mut names = plugin_keys(plugin);
    if let Some(i) = args.iter().position(|s| s == "--only") {
        let only = args.get(i + 1).map(String::as_str).unwrap_or("");
        if !KEYS.iter().any(|k| k.name == only) {
            println!("--only 는 jev · fish 중 하나");
            return Ok(2);
        }
        names = vec![if only == "fish" { "fish" } else { "jev" }];
    }
    if args.iter().any(|s| s == "--forget") {
        for name in names {
            let key = KEYS.iter().find(|k| k.name == name).unwrap();
            let gone = store.forget_secret(key.service, key.account)?;
            if gone.is_empty() {
                println!("- {} 저장된 것 없음", key.label);
            } else {
                println!("✓ {} 지움: {}", key.label, gone.join(", "));
            }
        }
        return Ok(0);
    }
    if args.iter().any(|s| s == "--check") {
        let mut missing = false;
        for name in names {
            let key = KEYS.iter().find(|k| k.name == name).unwrap();
            let (_, source) = store.load_secret(key.service, key.account, key.account)?;
            if source.is_empty() {
                println!(
                    "{} {} — 없음({plugin} setup{})",
                    if key.required { "✗" } else { "-" },
                    key.label,
                    if key.required {
                        String::new()
                    } else {
                        format!(" --only {name}")
                    }
                );
                missing |= key.required;
            } else {
                println!("✓ {} — {source}", key.label);
            }
        }
        return Ok(i32::from(missing));
    }
    let mut ok = true;
    for name in names {
        ok &= setup_one(
            store,
            KEYS.iter().find(|k| k.name == name).unwrap(),
            args.iter().any(|s| s == "--force"),
            plugin,
        )?;
    }
    Ok(i32::from(!ok))
}
#[cfg(test)]
mod tests {
    #[test]
    fn slide_asks_jev_only() {
        assert_eq!(super::plugin_keys("meta-slide"), vec!["jev"]);
        assert_eq!(super::plugin_keys("meta-motion"), vec!["jev", "fish"]);
    }
}
