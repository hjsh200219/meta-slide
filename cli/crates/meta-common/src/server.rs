//! Shared local HTTP listener and Tailscale account gate. Gallery content stays in the plugin.
mod gate;
pub use gate::Gate;

use anyhow::{Context, Result, anyhow};
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
pub struct Allowlist {
    pub ip: Option<String>,
    pub dns: Option<String>,
    pub hosts: HashSet<String>,
    pub peers: HashSet<String>,
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::String(value) => !value.is_empty(),
        Value::Array(value) => !value.is_empty(),
        Value::Object(value) => !value.is_empty(),
        Value::Number(value) => value.as_f64().is_some_and(|v| v != 0.0),
    }
}

pub fn refuse_reason(status: &Value) -> Option<&'static str> {
    let Some(me) = status
        .get("Self")
        .filter(|v| v.is_object() && !v.as_object().unwrap().is_empty())
    else {
        return Some("tailscale 상태를 읽지 못했습니다(tailscale status 확인)");
    };
    if truthy(&me["Tags"]) {
        return Some(
            "이 기기에 Tailscale 태그가 있어 같은 계정 기기만 받는 관문을 만들 수 없습니다 — 태그 없는 기기에서 실행하세요",
        );
    }
    let ipv4 = me["TailscaleIPs"].as_array().is_some_and(|ips| {
        ips.iter()
            .any(|v| v.as_str().is_some_and(|s| !s.contains(':')))
    });
    if me["UserID"].is_null() || !ipv4 {
        return Some("이 기기의 Tailscale 계정·주소를 읽지 못했습니다(tailscale status 확인)");
    }
    None
}

pub fn allowlist(status: &Value) -> Allowlist {
    if refuse_reason(status).is_some() {
        return Allowlist::default();
    }
    let me = &status["Self"];
    let ips = strings(&me["TailscaleIPs"]);
    let ip = ips.iter().find(|s| !s.contains(':')).cloned();
    let dns = me["DNSName"]
        .as_str()
        .map(|s| s.trim_end_matches('.').to_string())
        .filter(|s| !s.is_empty());
    let mut hosts: HashSet<String> = ip.clone().into_iter().collect();
    if let Some(name) = &dns {
        hosts.insert(name.clone());
        hosts.insert(name.split('.').next().unwrap_or(name).to_string());
    }
    let mut peers: HashSet<String> = ips.into_iter().collect();
    if let Some(nodes) = status["Peer"].as_object() {
        for peer in nodes.values() {
            if peer["UserID"] == me["UserID"] && !truthy(&peer["Tags"]) {
                peers.extend(strings(&peer["TailscaleIPs"]));
            }
        }
    }
    Allowlist {
        ip,
        dns,
        hosts,
        peers,
    }
}
fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

/// A bounded subprocess read used for system discovery, never for secrets.
fn output(command: &mut Command, timeout: Duration) -> Result<Vec<u8>> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow!("stdout unavailable"))?;
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).map(|_| bytes)
    });
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            let bytes = reader.join().map_err(|_| anyhow!("reader stopped"))??;
            return if status.success() {
                Ok(bytes)
            } else {
                Err(anyhow!("system command failed"))
            };
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            return Err(anyhow!("system command timed out"));
        }
        thread::sleep(Duration::from_millis(20));
    }
}

pub fn tailscale_status() -> Value {
    let program_files =
        std::env::var_os("ProgramFiles").unwrap_or_else(|| "C:\\Program Files".into());
    for program in [
        PathBuf::from("tailscale"),
        PathBuf::from("/Applications/Tailscale.app/Contents/MacOS/Tailscale"),
        PathBuf::from(program_files).join("Tailscale/tailscale.exe"),
    ] {
        if let Ok(mut cmd) = crate::process::command(program)
            && let Ok(bytes) = output(cmd.args(["status", "--json"]), Duration::from_secs(10))
            && let Ok(status) = serde_json::from_slice(&bytes)
        {
            return status;
        }
    }
    Value::Null
}

pub fn home() -> Result<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .ok_or_else(|| anyhow!("홈 폴더를 찾을 수 없습니다"))
}
pub fn expand_home(path: &Path) -> Result<PathBuf> {
    match path.to_str() {
        Some("~") => home(),
        Some(s) if s.starts_with("~/") || s.starts_with("~\\") => Ok(home()?.join(&s[2..])),
        _ => Ok(path.to_path_buf()),
    }
}
pub fn osc8(url: &str) -> String {
    format!("\u{1b}]8;;{url}\u{1b}\\{url}\u{1b}]8;;\u{1b}\\")
}

pub fn claim(pidfile: &Path, port: u16) -> Result<()> {
    let parent = pidfile
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    anyhow::ensure!(
        !pidfile.is_symlink(),
        "서버 PID 파일은 심볼릭 링크일 수 없습니다"
    );
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    writeln!(file, "{} {port}", std::process::id())?;
    file.persist(pidfile)?;
    Ok(())
}
fn read_pid(pidfile: &Path) -> Option<u32> {
    if !pidfile.symlink_metadata().ok()?.is_file() {
        return None;
    }
    fs::read_to_string(pidfile)
        .ok()?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}
fn listeners(port: u16) -> Option<Vec<u32>> {
    #[cfg(windows)]
    let bytes = output(crate::process::command("powershell.exe").ok()?.args(["-NoProfile", "-Command", &format!("(Get-NetTCPConnection -State Listen -LocalPort {port} -ErrorAction SilentlyContinue).OwningProcess | Select-Object -Unique")]), Duration::from_secs(30)).ok()?;
    #[cfg(not(windows))]
    let bytes = {
        // lsof exits 1 when the port is free. Binding below remains the source of truth.
        output(
            crate::process::command("lsof").ok()?.args([
                "-nP",
                "-t",
                &format!("-iTCP:{port}"),
                "-sTCP:LISTEN",
            ]),
            Duration::from_secs(30),
        )
        .ok()?
    };
    let mut pids: Vec<u32> = String::from_utf8_lossy(&bytes)
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    pids.sort_unstable();
    pids.dedup();
    Some(pids)
}
fn is_ours(pid: u32, markers: &[String]) -> bool {
    #[cfg(windows)]
    {
        let _ = (pid, markers);
        false
    }
    #[cfg(not(windows))]
    {
        let Ok(mut ps) = crate::process::command("ps") else {
            return false;
        };
        output(
            ps.args(["-p", &pid.to_string(), "-o", "command="]),
            Duration::from_secs(5),
        )
        .ok()
        .is_some_and(|bytes| {
            markers
                .iter()
                .any(|m| String::from_utf8_lossy(&bytes).contains(m))
        })
    }
}
pub fn bindable(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_ok()
}
pub fn free_port(port: u16, pidfile: &Path, markers: &[String]) -> bool {
    let Some(pids) = listeners(port) else {
        return bindable(port);
    };
    if pids.is_empty() {
        return true;
    }
    let Some(mine) = read_pid(pidfile) else {
        return false;
    };
    if mine == std::process::id() || pids != [mine] || !is_ours(mine, markers) {
        return false;
    }
    #[cfg(not(windows))]
    if crate::process::command("kill")
        .and_then(|mut cmd| cmd.args(["-TERM", &mine.to_string()]).status())
        .is_err()
    {
        return false;
    }
    #[cfg(windows)]
    if crate::process::command("taskkill")
        .and_then(|mut cmd| cmd.args(["/PID", &mine.to_string(), "/F"]).output())
        .is_err()
    {
        return false;
    }
    for _ in 0..20 {
        thread::sleep(Duration::from_millis(200));
        if bindable(port) {
            return true;
        }
    }
    false
}
pub fn pick_port(port: u16, pidfile: &Path, markers: &[String], tries: u16) -> Option<u16> {
    (0..tries)
        .filter_map(|n| port.checked_add(n))
        .find(|p| free_port(*p, pidfile, markers) && bindable(*p))
}

fn decode(target: &str) -> Result<String> {
    let mut bytes = Vec::with_capacity(target.len());
    let raw = target.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%'
            && i + 2 < raw.len()
            && let (Some(a), Some(b)) = (
                (raw[i + 1] as char).to_digit(16),
                (raw[i + 2] as char).to_digit(16),
            )
        {
            bytes.push((a * 16 + b) as u8);
            i += 3;
            continue;
        }
        bytes.push(raw[i]);
        i += 1;
    }
    let decoded = String::from_utf8(bytes)?;
    if decoded.chars().any(char::is_control) {
        return Err(anyhow!("Invalid control character"));
    }
    Ok(decoded)
}

fn request_path(target: &str) -> Result<(&str, &str)> {
    let (path, suffix) = target.split_at(target.find(['?', '#']).unwrap_or(target.len()));
    decode(suffix)?;
    let path = if let Some(rest) = path
        .strip_prefix("http://")
        .or_else(|| path.strip_prefix("https://"))
    {
        let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let host = decode(authority)?;
        anyhow::ensure!(
            !host.is_empty() && !host.contains(['/', '\\']),
            "Invalid host"
        );
        if path.is_empty() { "/" } else { path }
    } else {
        path
    };
    Ok((path, suffix))
}

/// Decode once and retain the original discard-dot-segments behavior.
pub fn path_parts(target: &str) -> Result<Vec<String>> {
    let (path, _) = request_path(target)?;
    let decoded = decode(path)?;
    if !path.starts_with('/') || decoded.starts_with("//") || decoded.contains('\\') {
        return Err(anyhow!("Invalid local path"));
    }
    let parts: Vec<String> = decoded
        .split('/')
        .filter(|s| !s.is_empty() && !matches!(*s, "." | ".."))
        .map(str::to_string)
        .collect();
    if parts.iter().any(|s| s.contains(':')) {
        return Err(anyhow!("Invalid local path"));
    }
    Ok(parts)
}

fn encode_path(path: &str) -> String {
    path.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'.' | b'-' | b'~') {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

#[derive(Debug)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
    pub content_type: String,
    pub headers: Vec<(String, String)>,
}
impl HttpResponse {
    pub fn error(status: u16, message: &str) -> Self {
        Self { status, body: format!("<!DOCTYPE HTML>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>Error response</title></head><body><h1>Error response</h1><p>Error code: {status}</p><p>Message: {message}.</p></body></html>\n").into_bytes(), content_type: "text/html;charset=utf-8".into(), headers: Vec::new() }
    }
    pub fn bytes(bytes: Vec<u8>, content_type: &str) -> Self {
        Self {
            status: 200,
            body: bytes,
            content_type: content_type.into(),
            headers: Vec::new(),
        }
    }
}
/// Follow filesystem links only when their destination remains under the allowed root.
pub fn static_file(root: &Path, relative: &[String], target: &str) -> HttpResponse {
    let path = relative
        .iter()
        .fold(root.to_path_buf(), |p, part| p.join(part));
    let Ok(base) = root.canonicalize() else {
        return HttpResponse::error(404, "File not found");
    };
    let Ok(mut path) = path.canonicalize() else {
        return HttpResponse::error(404, "File not found");
    };
    if !path.starts_with(&base) {
        return HttpResponse::error(403, "Invalid local path");
    }
    if path.is_dir() {
        let Ok((url_path, suffix)) = request_path(target) else {
            return HttpResponse::error(403, "Invalid local path");
        };
        let Ok(parts) = path_parts(target) else {
            return HttpResponse::error(403, "Invalid local path");
        };
        if !url_path.ends_with('/') {
            let mut location = String::from("/");
            for part in parts {
                location.push_str(&encode_path(&part));
                location.push('/');
            }
            location.push_str(suffix);
            let mut response = HttpResponse::bytes(Vec::new(), "text/html");
            response.status = 301;
            response.headers.push(("Location".into(), location));
            return response;
        }
        if path.join("index.html").is_file() {
            path = path.join("index.html");
        } else if path.join("index.htm").is_file() {
            path = path.join("index.htm");
        } else {
            return directory_listing(&path, url_path);
        }
    }
    let Ok(canonical) = path.canonicalize() else {
        return HttpResponse::error(404, "File not found");
    };
    if !canonical.starts_with(&base) {
        return HttpResponse::error(403, "Invalid local path");
    }
    match fs::read(&canonical) {
        Ok(bytes) => {
            let mut response = HttpResponse::bytes(bytes, mime(&canonical));
            if let Ok(modified) = fs::metadata(&canonical).and_then(|m| m.modified()) {
                response
                    .headers
                    .push(("Last-Modified".into(), httpdate::fmt_http_date(modified)));
            }
            response
        }
        Err(_) => HttpResponse::error(404, "File not found"),
    }
}

fn directory_listing(path: &Path, url_path: &str) -> HttpResponse {
    let Ok(entries) = fs::read_dir(path) else {
        return HttpResponse::error(404, "No permission to list directory");
    };
    let mut entries: Vec<_> = entries.filter_map(std::result::Result::ok).collect();
    entries.sort_by_key(|entry| entry.file_name().to_string_lossy().to_lowercase());
    let escape = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let title = format!("Directory listing for {}", escape(url_path));
    let mut lines = vec![
        "<!DOCTYPE HTML>".to_string(),
        "<html lang=\"en\">".into(),
        "<head>".into(),
        "<meta charset=\"utf-8\">".into(),
        format!("<title>{title}</title>"),
        "</head>".into(),
        "<body>".into(),
        format!("<h1>{title}</h1>"),
        "<hr>".into(),
        "<ul>".into(),
    ];
    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_string();
        let directory = entry.path().is_dir();
        let link = format!("{name}{}", if directory { "/" } else { "" });
        let display = format!(
            "{name}{}",
            if entry.path().is_symlink() {
                "@"
            } else if directory {
                "/"
            } else {
                ""
            }
        );
        let encoded = encode_path(&link);
        lines.push(format!(
            "<li><a href=\"{encoded}\">{}</a></li>",
            escape(&display)
        ));
    }
    lines.extend([
        "</ul>".into(),
        "<hr>".into(),
        "</body>".into(),
        "</html>".into(),
    ]);
    HttpResponse::bytes(lines.join("\n").into_bytes(), "text/html; charset=utf-8")
}
fn mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "json" | "map" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/vnd.microsoft.icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "pdf" => "application/pdf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "txt" | "md" => "text/plain",
        _ => "application/octet-stream",
    }
}

pub type Route = dyn Fn(&str) -> HttpResponse + Send + Sync + 'static;
fn connection(mut stream: TcpStream, gate: &Gate, route: &Route) -> Result<()> {
    // macOS can inherit O_NONBLOCK from accept's listener.
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let client = stream.peer_addr()?.ip().to_string();
    let mut bytes = Vec::new();
    let mut buf = [0u8; 1024];
    while bytes.len() <= 65536 {
        let size = stream.read(&mut buf)?;
        if size == 0 {
            return Ok(());
        }
        bytes.extend_from_slice(&buf[..size]);
        if bytes.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    let request = String::from_utf8_lossy(&bytes);
    let mut lines = request.split("\r\n");
    let first = lines.next().unwrap_or("");
    let mut words = first.split_whitespace();
    let method = words.next().unwrap_or("");
    let target = words.next().unwrap_or("");
    let headers: Vec<_> = lines
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_once(':'))
        .collect();
    let hosts: Vec<_> = headers
        .iter()
        .filter(|(key, _)| key.eq_ignore_ascii_case("host"))
        .map(|(_, value)| value.trim_start_matches([' ', '\t']))
        .collect();
    let mut response = if bytes.len() > 65536 {
        HttpResponse::error(431, "Line too long")
    } else if hosts.len() != 1 || !gate.allowed(&client, hosts[0]) {
        HttpResponse::error(403, "Invalid local request")
    } else if !matches!(method, "GET" | "HEAD") {
        HttpResponse::error(501, "Unsupported method")
    } else {
        route(target)
    };
    if response.status == 200
        && !headers
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case("if-none-match"))
        && let Some(since) = headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("if-modified-since"))
            .and_then(|(_, value)| httpdate::parse_http_date(value.trim()).ok())
        && let Some(modified) = response
            .headers
            .iter()
            .find(|(key, _)| key == "Last-Modified")
            .and_then(|(_, value)| httpdate::parse_http_date(value).ok())
        && modified <= since
    {
        response.status = 304;
        response.body.clear();
    }
    let reason = match response.status {
        200 => "OK",
        301 => "Moved Permanently",
        304 => "Not Modified",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        _ => "Internal Server Error",
    };
    write!(
        stream,
        "HTTP/1.0 {} {}\r\nServer: meta-common\r\nDate: {}\r\nContent-type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        response.status,
        reason,
        httpdate::fmt_http_date(std::time::SystemTime::now()),
        response.content_type,
        response.body.len()
    )?;
    for (key, value) in response.headers {
        write!(stream, "{key}: {value}\r\n")?;
    }
    stream.write_all(b"\r\n")?;
    if method != "HEAD" {
        stream.write_all(&response.body)?;
    }
    Ok(())
}

pub struct Config {
    pub plugin_name: String,
    pub port: u16,
    pub root: PathBuf,
    pub local: bool,
    pub open: bool,
    pub url_path: String,
    pub label: String,
    pub help_command: String,
    pub process_markers: Vec<String>,
    pub browser_pairing: Option<PathBuf>,
    pub idle_timeout: Duration,
}
impl Config {
    pub fn new(plugin_name: &str, root: PathBuf, port: u16) -> Self {
        Self {
            plugin_name: plugin_name.into(),
            root,
            port,
            local: false,
            open: true,
            url_path: "/".into(),
            label: format!("{plugin_name} 갤러리"),
            help_command: format!("{plugin_name} help"),
            process_markers: vec!["serve.py".into(), plugin_name.to_string()],
            browser_pairing: None,
            idle_timeout: Duration::from_secs(2 * 3600),
        }
    }
}
pub fn open_browser(url: &str) {
    #[cfg(target_os = "macos")]
    let program = "/usr/bin/open";
    #[cfg(windows)]
    let program = "rundll32.exe";
    #[cfg(all(not(target_os = "macos"), not(windows)))]
    let program = "xdg-open";
    let Ok(mut cmd) = crate::process::command(program) else {
        return;
    };
    #[cfg(windows)]
    cmd.arg("url.dll,FileProtocolHandler");
    let _ = cmd
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
/// Bind loopback first. The additional Tailscale listener is available only after account validation.
pub fn run(config: Config, route: Arc<Route>) -> Result<()> {
    let allowed = if config.local {
        let status = tailscale_status();
        if let Some(why) = refuse_reason(&status) {
            return Err(anyhow!("--local 입구를 열지 않았습니다 — {why}"));
        }
        allowlist(&status)
    } else {
        Allowlist::default()
    };
    let pidfile = config.root.join("serve.pid");
    let port = if config.local {
        pick_port(config.port, &pidfile, &config.process_markers, 10)
            .ok_or_else(|| anyhow!("포트를 열 수 없습니다 — --port 로 바꿔 주세요"))?
    } else {
        config.port
    };
    let listener = TcpListener::bind(("127.0.0.1", port))
        .or_else(|error| {
            if config.local {
                Err(error)
            } else {
                TcpListener::bind(("127.0.0.1", 0))
            }
        })
        .context("로컬 포트를 열 수 없습니다")?;
    let port = listener.local_addr()?.port();
    let mut listeners = vec![listener];
    if let Some(ip) = &allowed.ip {
        listeners.push(TcpListener::bind((ip.parse::<IpAddr>()?, port))?);
    }
    let gate = Arc::new(Gate::new(port, allowed.hosts, allowed.peers));
    if config.local {
        claim(&pidfile, port)?;
        let url = format!(
            "http://{}:{port}{}",
            allowed.dns.as_ref().or(allowed.ip.as_ref()).unwrap(),
            config.url_path
        );
        println!(
            "내 PC 에서 열기: {}  (같은 Tailscale 계정 기기만 · 2시간 쉬면 꺼짐)",
            osc8(&url)
        );
        if let Some(pairing) = config.browser_pairing
            && let Some(value) = fs::read(pairing)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            && let Some(device) = value["deviceId"].as_str()
        {
            println!("LOCAL_BROWSER={device}");
        }
        println!("LOCAL_URL={url}");
    } else {
        let url = format!("http://127.0.0.1:{port}{}", config.url_path);
        println!(
            "{} → {url}  (끄기 Ctrl-C · 사용법은 {})",
            config.label, config.help_command
        );
        if config.open {
            open_browser(&url);
        }
    }
    std::io::stdout().flush()?;
    let stop = Arc::new(AtomicBool::new(false));
    let signal_stop = stop.clone();
    ctrlc::set_handler(move || signal_stop.store(true, Ordering::Relaxed))
        .context("종료 신호 처리기를 설정하지 못했습니다")?;
    serve(
        listeners,
        gate,
        route,
        stop,
        config.local.then_some(config.idle_timeout),
    )
}
pub fn serve(
    listeners: Vec<TcpListener>,
    gate: Arc<Gate>,
    route: Arc<Route>,
    stop: Arc<AtomicBool>,
    idle: Option<Duration>,
) -> Result<()> {
    for listener in &listeners {
        listener.set_nonblocking(true)?;
    }
    while !stop.load(Ordering::Relaxed) && !idle.is_some_and(|timeout| gate.idle_for() > timeout) {
        for listener in &listeners {
            match listener.accept() {
                Ok((stream, _)) => {
                    let gate = gate.clone();
                    let route = route.clone();
                    thread::spawn(move || {
                        let _ = connection(stream, &gate, route.as_ref());
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn temp() -> PathBuf {
        tempfile::Builder::new()
            .prefix("meta-server-")
            .tempdir()
            .unwrap()
            .keep()
    }
    #[test]
    fn tagged_nodes_are_excluded() {
        let mut status = json!({"Self":{"UserID":1,"TailscaleIPs":["100.1.1.1","fd7a::1"],"DNSName":"machine.tail.ts.net."},"Peer":{"tagged":{"UserID":1,"TailscaleIPs":["100.4.4.4"],"Tags":["tag:server"]},"same":{"UserID":1,"TailscaleIPs":["100.2.2.2"]},"other":{"UserID":2,"TailscaleIPs":["100.3.3.3"]}}});
        let allowed = allowlist(&status);
        assert_eq!(allowed.ip.as_deref(), Some("100.1.1.1"));
        assert_eq!(allowed.dns.as_deref(), Some("machine.tail.ts.net"));
        assert!(allowed.peers.contains("100.2.2.2"));
        assert!(!allowed.peers.contains("100.3.3.3"));
        assert!(!allowed.peers.contains("100.4.4.4"));
        status["Self"]["Tags"] = json!(["tag:server"]);
        assert!(refuse_reason(&status).is_some());
        assert!(allowlist(&status).ip.is_none());
        assert!(refuse_reason(&json!({})).is_some());
    }
    #[test]
    fn route_decoding_preserves_dot_discard_and_blocks_windows_escape() {
        assert_eq!(
            path_parts("/data/%2e%2e/slide.py?x=1").unwrap(),
            ["data", "slide.py"]
        );
        assert_eq!(
            path_parts("/data/%ED%95%9C%EA%B8%80.txt").unwrap(),
            ["data", "한글.txt"]
        );
        assert!(path_parts("/data/..%5Csecret").is_err());
        assert!(path_parts("/data/C:%5Csecret").is_err());
        assert!(path_parts("/data/x%00y").is_err());
    }
    #[test]
    fn sockets_enforce_host_get_head_and_bind_loopback() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        assert!(listener.local_addr().unwrap().ip().is_loopback());
        let port = listener.local_addr().unwrap().port();
        let gate = Arc::new(Gate::new(port, HashSet::new(), HashSet::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let server_stop = stop.clone();
        let thread = thread::spawn(move || {
            serve(
                vec![listener],
                gate,
                Arc::new(|_| {
                    let mut response = HttpResponse::bytes(b"hello".to_vec(), "text/plain");
                    response.headers.push((
                        "Last-Modified".into(),
                        "Thu, 01 Jan 1970 00:00:00 GMT".into(),
                    ));
                    response
                }),
                server_stop,
                None,
            )
            .unwrap()
        });
        for (method, host, status, body) in [
            ("GET", format!("127.0.0.1:{port}"), 200, true),
            ("HEAD", format!("localhost:{port}"), 200, false),
            ("GET", format!("evil.test:{port}"), 403, false),
            ("GET", "localhost:1".into(), 403, false),
            ("GET", format!("localhost:{port} "), 403, false),
        ] {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(stream, "{method} / HTTP/1.0\r\nHost: {host}\r\n\r\n").unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).unwrap();
            assert!(
                response.starts_with(&format!("HTTP/1.0 {status} ")),
                "{response}"
            );
            if body {
                assert!(response.ends_with("hello"));
            }
            if method == "HEAD" {
                assert!(response.ends_with("\r\n\r\n"));
            }
        }
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(stream, "GET / HTTP/1.0\r\nHost: localhost:{port}\r\nIf-Modified-Since: Thu, 01 Jan 1970 00:00:00 GMT\r\n\r\n").unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.0 304 "));
        assert!(response.ends_with("\r\n\r\n"));
        stop.store(true, Ordering::Relaxed);
        thread.join().unwrap();
    }
    #[test]
    fn static_files_stay_in_root() {
        let dir = temp();
        let root = dir.join("root");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("index.html"), b"ok").unwrap();
        fs::write(dir.join("private"), b"secret").unwrap();
        let response = static_file(&root, &[], "/");
        assert_eq!(response.body, b"ok");
        assert!(
            response
                .headers
                .iter()
                .any(|(key, value)| key == "Last-Modified"
                    && httpdate::parse_http_date(value).is_ok())
        );
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("private"), root.join("link")).unwrap();
            assert_eq!(static_file(&root, &["link".into()], "/link").status, 403);
        }
        assert_eq!(
            static_file(&root, &["missing".into()], "/missing").status,
            404
        );
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn redirect_uses_only_validated_local_segments() {
        let dir = tempfile::tempdir().unwrap();
        let relative = ["folder".to_owned()];
        fs::create_dir(dir.path().join("folder")).unwrap();
        for target in [
            "//evil.example/folder",
            "x://evil.example/folder",
            "/\\evil.example/folder",
            "/%2fevil.example/folder",
            "/%5cevil.example/folder",
            "/%09/evil.example",
            "/%0d%0a/folder",
            "\t//evil.example",
            "http://a//evil.example",
            "/folder?x=%0a",
        ] {
            assert!(path_parts(target).is_err(), "{target:?}");
            let r = static_file(dir.path(), &relative, target);
            assert_eq!(r.status, 403, "{target:?}");
            assert!(r.headers.is_empty());
        }
        for target in [
            "http://other.example/data/../한%20글?x=1",
            "https://other.example/data/한%20글?x=1",
            "/data/한%20글?x=1",
        ] {
            let r = static_file(dir.path(), &relative, target);
            assert_eq!(r.status, 301);
            assert_eq!(
                r.headers,
                [("Location".into(), "/data/%ED%95%9C%20%EA%B8%80/?x=1".into())]
            );
        }
    }
    #[test]
    fn directories_redirect_list_and_escape_names() {
        let root = temp();
        fs::create_dir(root.join("folder")).unwrap();
        fs::write(root.join("folder/한글 & 파일.txt"), b"text").unwrap();
        let response = static_file(&root, &["folder".into()], "/data/folder?x=1");
        assert_eq!(response.status, 301);
        assert!(
            response
                .headers
                .contains(&("Location".into(), "/data/folder/?x=1".into()))
        );
        let response = static_file(&root, &["folder".into()], "/data/folder/");
        assert_eq!(response.status, 200);
        let html = String::from_utf8(response.body).unwrap();
        assert!(html.contains("한글 &amp; 파일.txt"));
        assert!(html.contains("%ED%95%9C%EA%B8%80%20%26%20%ED%8C%8C%EC%9D%BC.txt"));
        fs::write(root.join("folder/index.htm"), b"index").unwrap();
        assert_eq!(
            static_file(&root, &["folder".into()], "/data/folder/").body,
            b"index"
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn occupied_foreign_port_is_preserved() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let root = temp();
        let pidfile = root.join("serve.pid");
        claim(&pidfile, port).unwrap();
        assert!(!free_port(port, &pidfile, &["meta-slide".into()]));
        assert!(TcpStream::connect(("127.0.0.1", port)).is_ok());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn idle_listener_stops_without_request() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let gate = Arc::new(Gate::new(
            listener.local_addr().unwrap().port(),
            HashSet::new(),
            HashSet::new(),
        ));
        let start = Instant::now();
        serve(
            vec![listener],
            gate,
            Arc::new(|_| HttpResponse::bytes(Vec::new(), "text/plain")),
            Arc::new(AtomicBool::new(false)),
            Some(Duration::from_millis(20)),
        )
        .unwrap();
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[cfg(unix)]
    #[test]
    fn pidfile_never_follows_external_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("other");
        fs::write(&outside, "54321 8766\n").unwrap();
        let pid = dir.path().join("serve.pid");
        std::os::unix::fs::symlink(&outside, &pid).unwrap();
        assert_eq!(read_pid(&pid), None);
        assert!(claim(&pid, 8766).is_err());
        assert_eq!(fs::read_to_string(outside).unwrap(), "54321 8766\n");
    }
    #[cfg(unix)]
    #[test]
    #[ignore = "subprocess fixture, invoked by owned_old_server_is_replaced"]
    fn owned_server_helper() {
        let Ok(port) = std::env::var("META_COMMON_TEST_PORT") else {
            return;
        };
        let port: u16 = port.parse().unwrap();
        let _listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
        println!("READY");
        std::io::stdout().flush().unwrap();
        loop {
            thread::sleep(Duration::from_secs(1));
        }
    }

    #[cfg(unix)]
    #[test]
    fn owned_old_server_is_replaced() {
        use std::io::{BufRead, BufReader};
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "server::tests::owned_server_helper",
                "--ignored",
                "--nocapture",
            ])
            .env("META_COMMON_TEST_PORT", port.to_string())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        loop {
            line.clear();
            assert!(
                reader.read_line(&mut line).unwrap() > 0,
                "helper did not start"
            );
            if line.contains("READY") {
                break;
            }
        }
        let root = temp();
        let pidfile = root.join("serve.pid");
        fs::write(&pidfile, format!("{} {port}\n", child.id())).unwrap();
        // A stale pid file never authorizes a process whose command no longer matches.
        assert!(!free_port(
            port,
            &pidfile,
            &["unrelated-server-name".into()]
        ));
        let discoverable = listeners(port).is_some();
        let replaced = free_port(
            port,
            &pidfile,
            &["server::tests::owned_server_helper".into()],
        );
        if !replaced {
            let _ = child.kill();
        }
        child.wait().unwrap();
        fs::remove_dir_all(root).unwrap();
        assert_eq!(replaced, discoverable);
        assert!(bindable(port));
    }
}
