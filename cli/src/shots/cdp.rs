//! 설치된 브라우저를 전용 임시 프로필로 실행하는 CDP 연결.
use anyhow::{Context, Result, bail};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::sync::{
    Once,
    atomic::{AtomicBool, Ordering},
};
use std::{
    collections::{HashSet, VecDeque},
    env, fs, io,
    net::{Ipv4Addr, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Stdio},
    thread,
    time::{Duration, Instant},
};
use tungstenite::{Message, WebSocket};
static CANCELLED: AtomicBool = AtomicBool::new(false);
static SIGNALS: Once = Once::new();
#[cfg(unix)]
extern "C" fn cancelled(_: i32) {
    CANCELLED.store(true, Ordering::Relaxed);
}
#[cfg(windows)]
unsafe extern "system" fn cancelled(_: u32) -> i32 {
    CANCELLED.store(true, Ordering::Relaxed);
    1
}
fn install_signals() {
    SIGNALS.call_once(|| {
        #[cfg(unix)]
        {
            unsafe extern "C" {
                fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
            }
            for sig in [1, 2, 15] {
                unsafe {
                    signal(sig, cancelled);
                }
            }
        }
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn SetConsoleCtrlHandler(
                    handler: Option<unsafe extern "system" fn(u32) -> i32>,
                    add: i32,
                ) -> i32;
            }
            unsafe {
                SetConsoleCtrlHandler(Some(cancelled), 1);
            }
        }
    });
}

pub struct Browser {
    child: Child,
    _profile: tempfile::TempDir,
    ws: WebSocket<TcpStream>,
    id: u64,
    session: String,
    events: VecDeque<Value>,
}
fn executable() -> Result<PathBuf> {
    if let Some(p) = env::var_os("META_SLIDE_BROWSER") {
        let p = PathBuf::from(p);
        if p.is_absolute() && p.is_file() {
            return Ok(p);
        }
        bail!(
            "META_SLIDE_BROWSER에 지정한 브라우저가 없습니다. Chrome·Edge·Chromium 실행 파일의 절대 경로를 확인하세요."
        );
    }
    let mut candidates: Vec<PathBuf> = vec![];
    #[cfg(target_os = "macos")]
    for name in ["Google Chrome", "Microsoft Edge", "Chromium"] {
        candidates.push(PathBuf::from(format!(
            "/Applications/{name}.app/Contents/MacOS/{name}"
        )));
        if let Some(home) = env::var_os("HOME") {
            candidates.push(
                PathBuf::from(home).join(format!("Applications/{name}.app/Contents/MacOS/{name}")),
            );
        }
    }
    #[cfg(windows)]
    for root in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
        if let Some(root) = env::var_os(root) {
            for path in [
                "Google/Chrome/Application/chrome.exe",
                "Microsoft/Edge/Application/msedge.exe",
                "Chromium/Application/chrome.exe",
            ] {
                candidates.push(PathBuf::from(&root).join(path));
            }
        }
    }
    for dir in meta_common::process::search_path() {
        for name in [
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "microsoft-edge",
            "chrome.exe",
            "msedge.exe",
        ] {
            candidates.push(dir.join(name));
        }
    }
    candidates.into_iter().find(|p|p.is_absolute() && p.is_file()).context("캡처할 브라우저가 없습니다. Chrome·Edge·Chromium 중 하나를 설치한 뒤 shots를 다시 실행하세요. 실행 파일은 META_SLIDE_BROWSER로 지정할 수 있습니다.")
}
fn endpoint(s: &str) -> Result<(u16, &str)> {
    let mut lines = s.lines();
    let port = lines
        .next()
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|p| !matches!(p, 0 | 9222 | 9224 | 9226 | 9228 | 9232 | 9234))
        .context("임시 브라우저 CDP 포트가 잘못됐습니다")?;
    let path = lines
        .next()
        .filter(|p| {
            p.strip_prefix("/devtools/browser/").is_some_and(|s| {
                !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
            })
        })
        .context("임시 브라우저 CDP 경로가 잘못됐습니다")?;
    Ok((port, path))
}
impl Browser {
    pub fn launch(width: u32, height: u32) -> Result<Self> {
        install_signals();
        let exe = executable()?;
        let profile = tempfile::Builder::new()
            .prefix("meta-slide-browser-")
            .tempdir()?;
        let mut cmd = meta_common::process::command(exe)?;
        cmd.current_dir(profile.path());
        cmd.args([
            "--headless=new",
            "--remote-debugging-port=0",
            "--remote-debugging-address=127.0.0.1",
            "--no-first-run",
            "--use-mock-keychain",
            "--no-default-browser-check",
            "--disable-background-networking",
            "--disable-extensions",
            "--disable-renderer-backgrounding",
            "--disable-background-timer-throttling",
            "--disable-backgrounding-occluded-windows",
            "--disable-dev-shm-usage",
            "--hide-scrollbars",
            "--force-color-profile=srgb",
        ])
        .arg(format!("--user-data-dir={}", profile.path().display()))
        .arg(format!("--window-size={width},{height}"))
        .arg("about:blank")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        let mut child = cmd.spawn().context("브라우저를 시작할 수 없습니다")?;
        let start = Instant::now();
        let connection = (|| -> Result<WebSocket<TcpStream>> {
            loop {
                if let Some(status) = child.try_wait()? {
                    bail!("브라우저가 준비 전에 종료됐습니다 ({status})");
                }
                if let Ok(s) = fs::read_to_string(profile.path().join("DevToolsActivePort"))
                    && s.lines().count() >= 2
                {
                    let (port, path) = endpoint(&s)?;
                    let tcp = TcpStream::connect_timeout(
                        &(Ipv4Addr::LOCALHOST, port).into(),
                        Duration::from_secs(3),
                    )?;
                    tcp.set_read_timeout(Some(Duration::from_secs(5)))?;
                    tcp.set_write_timeout(Some(Duration::from_secs(5)))?;
                    let (ws, _) = tungstenite::client(format!("ws://127.0.0.1:{port}{path}"), tcp)?;
                    ws.get_ref()
                        .set_read_timeout(Some(Duration::from_millis(150)))?;
                    return Ok(ws);
                }
                if start.elapsed() > Duration::from_secs(20) {
                    bail!(
                        "브라우저 시작 시간이 초과됐습니다. Chrome·Edge·Chromium 설치 상태를 확인하세요."
                    );
                }
                thread::sleep(Duration::from_millis(50));
            }
        })();
        let ws = match connection {
            Ok(v) => v,
            Err(e) => {
                terminate(&mut child);
                return Err(e);
            }
        };
        let mut b = Self {
            child,
            _profile: profile,
            ws,
            id: 0,
            session: String::new(),
            events: VecDeque::new(),
        };
        let target = b.call("Target.createTarget", json!({"url":"about:blank"}))?;
        let attached = b.call(
            "Target.attachToTarget",
            json!({"targetId":target["targetId"],"flatten":true}),
        )?;
        b.call(
            "Target.activateTarget",
            json!({"targetId":target["targetId"]}),
        )?;
        b.session = attached["sessionId"]
            .as_str()
            .context("브라우저 페이지 연결 실패")?
            .into();
        for method in ["Page.enable", "Network.enable", "Runtime.enable"] {
            b.call(method, json!({}))?;
        }
        b.call(
            "Emulation.setDeviceMetricsOverride",
            json!({"width":width,"height":height,"deviceScaleFactor":1,"mobile":false}),
        )?;
        b.call("Emulation.setEmulatedMedia", json!({"media":"screen"}))?;
        Ok(b)
    }
    fn read(&mut self) -> Result<Option<Value>> {
        if CANCELLED.load(Ordering::Relaxed) {
            bail!("캡처 실행이 중단됐습니다");
        }
        match self.ws.read() {
            Ok(Message::Text(s)) => Ok(Some(serde_json::from_str(&s)?)),
            Ok(Message::Close(_)) => bail!("브라우저 연결이 닫혔습니다"),
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Ok(None)
            }
            Err(e) => Err(e.into()),
            _ => Ok(None),
        }
    }
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.id += 1;
        let mut req = json!({"id":self.id,"method":method,"params":params});
        if !self.session.is_empty() {
            req["sessionId"] = json!(self.session);
        }
        self.ws.send(Message::Text(req.to_string().into()))?;
        let start = Instant::now();
        loop {
            if start.elapsed() > Duration::from_secs(65) {
                bail!("{method} 응답 시간 초과");
            }
            if let Some(mut msg) = self.read()? {
                if msg["id"] == self.id {
                    if let Some(error) = msg.get("error") {
                        bail!("{method}: {error}");
                    }
                    return Ok(msg["result"].take());
                }
                if msg["method"].is_string() && msg["sessionId"].as_str() == Some(&self.session) {
                    self.events.push_back(msg);
                }
            }
        }
    }
    pub fn evaluate(&mut self, expression: &str) -> Result<Value> {
        let e = expression.trim();
        let expr = if e.starts_with("() =>") || e.starts_with("async () =>") {
            format!("({e})()")
        } else {
            e.to_owned()
        };
        let mut result = self.call(
            "Runtime.evaluate",
            json!({"expression":expr,"returnByValue":true,"awaitPromise":true}),
        )?;
        if let Some(e) = result.get("exceptionDetails") {
            bail!("화면 검사 실패: {e}");
        }
        Ok(result["result"]["value"].take())
    }
    pub fn navigate(&mut self, path: &Path) -> Result<()> {
        let path = crate::absolute(path)?;
        anyhow::ensure!(
            path.is_file(),
            "덱 파일을 열 수 없습니다: {}",
            path.display()
        );
        let url = url::Url::from_file_path(path)
            .map_err(|_| anyhow::anyhow!("로컬 파일 주소를 만들 수 없습니다"))?;
        self.events.clear();
        let nav = self.call("Page.navigate", json!({"url":url.as_str()}))?;
        if let Some(e) = nav.get("errorText") {
            bail!("덱을 열 수 없습니다: {e}");
        }
        let start = Instant::now();
        let mut last = Instant::now();
        let mut pending = HashSet::new();
        let mut loaded = false;
        loop {
            let message = if let Some(e) = self.events.pop_front() {
                Some(e)
            } else {
                self.read()?
            };
            if let Some(e) = message {
                match e["method"].as_str().unwrap_or("") {
                    "Network.requestWillBeSent" => {
                        pending.insert(e["params"]["requestId"].to_string());
                        last = Instant::now();
                    }
                    "Network.loadingFinished" | "Network.loadingFailed" => {
                        pending.remove(&e["params"]["requestId"].to_string());
                        last = Instant::now();
                    }
                    "Page.loadEventFired" => loaded = true,
                    _ => {}
                }
            }
            if loaded && pending.is_empty() && last.elapsed() > Duration::from_millis(500) {
                break;
            }
            if start.elapsed() > Duration::from_secs(60) {
                bail!("덱의 네트워크 로딩 시간이 초과됐습니다 (60초)");
            }
        }
        self.evaluate("document.fonts.ready.then(() => true)")?;
        Ok(())
    }
    pub fn screenshot_png(&mut self) -> Result<Vec<u8>> {
        let value = self.call(
            "Page.captureScreenshot",
            json!({"format":"png","captureBeyondViewport":false,"fromSurface":true}),
        )?;
        Ok(STANDARD.decode(value["data"].as_str().context("캡처 데이터 누락")?)?)
    }
    pub fn arrow_right(&mut self) -> Result<()> {
        self.call("Input.dispatchKeyEvent",json!({"type":"keyDown","key":"ArrowRight","code":"ArrowRight","windowsVirtualKeyCode":39,"nativeVirtualKeyCode":39}))?;
        self.call("Input.dispatchKeyEvent",json!({"type":"keyUp","key":"ArrowRight","code":"ArrowRight","windowsVirtualKeyCode":39,"nativeVirtualKeyCode":39}))?;
        Ok(())
    }
}
fn terminate(child: &mut Child) {
    if matches!(child.try_wait(), Ok(None)) {
        #[cfg(unix)]
        {
            unsafe extern "C" {
                fn kill(pid: i32, sig: i32) -> i32;
            }
            unsafe {
                kill(-(child.id() as i32), 15);
            }
        }
        #[cfg(windows)]
        {
            let _ = meta_common::process::command("taskkill").and_then(|mut cmd| {
                cmd.args(["/PID", &child.id().to_string(), "/T", "/F"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
            });
        }
        let start = Instant::now();
        while matches!(child.try_wait(), Ok(None)) && start.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(20));
        }
        let _ = child.kill();
    }
    let _ = child.wait();
}
impl Drop for Browser {
    fn drop(&mut self) {
        terminate(&mut self.child);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_debugging_endpoints_are_rejected() {
        for port in [0, 9222, 9224, 9226, 9228, 9232, 9234] {
            assert!(endpoint(&format!("{port}\n/devtools/browser/abc")).is_err());
        }
        assert!(endpoint("50123\n//example.com").is_err());
        assert_eq!(
            endpoint("50123\n/devtools/browser/123-ab").unwrap().0,
            50123
        );
    }
}
