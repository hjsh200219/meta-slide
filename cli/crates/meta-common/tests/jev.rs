use meta_common::jev::{self, Store};
use serde_json::json;

#[test]
fn file_backend_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::file_only(dir.path());
    let value = "synthetic-unit-test-value";
    let location = store
        .save_secret("typesafe-jev", "JEV_API_KEY", value)
        .unwrap();
    assert_eq!(
        std::path::Path::new(&location),
        dir.path().join("typesafe-jev").join("key")
    );
    store
        .save_secret("fish-audio", "FISH_AUDIO_API_KEY", "synthetic-fish-value")
        .unwrap();
    assert_eq!(
        store
            .stored_secret("typesafe-jev", "JEV_API_KEY")
            .unwrap()
            .0
            .as_deref(),
        Some(value)
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&location).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    assert_eq!(
        store
            .forget_secret("typesafe-jev", "JEV_API_KEY")
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        store
            .stored_secret("typesafe-jev", "JEV_API_KEY")
            .unwrap()
            .0,
        None
    );
    assert_eq!(
        store
            .stored_secret("fish-audio", "FISH_AUDIO_API_KEY")
            .unwrap()
            .0
            .as_deref(),
        Some("synthetic-fish-value")
    );
    assert!(
        store
            .save_secret("typesafe-jev", "JEV_API_KEY", "bad\nkey")
            .is_err()
    );
}

#[test]
fn environment_file_fallback_preserves_order_and_quotes() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first");
    let second = dir.path().join("second");
    std::fs::write(&first, "SYNTHETIC_META_COMMON_KEY='first-value'\n").unwrap();
    std::fs::write(&second, "SYNTHETIC_META_COMMON_KEY=second-value\n").unwrap();
    let mut store = Store::file_only(dir.path().join("config"));
    store.env_files = vec![first.clone(), second];
    assert_eq!(
        store
            .load_secret("test-service", "test-account", "SYNTHETIC_META_COMMON_KEY")
            .unwrap(),
        (Some("first-value".into()), first.display().to_string())
    );
    store
        .save_secret("test-service", "test-account", "stored-value")
        .unwrap();
    assert_eq!(
        store
            .load_secret("test-service", "test-account", "SYNTHETIC_META_COMMON_KEY")
            .unwrap()
            .0
            .as_deref(),
        Some("stored-value")
    );
}

#[test]
fn image_score_box_and_empty_request() {
    assert_eq!(
        jev::image_asset(&[255, 255], "png").unwrap()["data_base64"],
        "//8="
    );
    assert!(jev::image_asset(b"data", "webp").is_err());
    assert_eq!(
        jev::score("평가", json!(["낮음", "높음"]))["criteria"],
        json!(["낮음", "높음"])
    );
    let answers = json!({"score":{"type":"score","score":"2","confidence":0.9},"box":{"type":"box","box":{"top":0,"bottom":1,"left":0.1,"right":0.8},"confidence":0.7}});
    assert_eq!(jev::score_of(&answers, "score"), (Some(2.), 0.9));
    assert_eq!(
        jev::box_of(&answers, "box"),
        (
            Some(json!({"top":0.,"bottom":1.,"left":0.1,"right":0.8})),
            0.7
        )
    );
    assert_eq!(
        jev::ask(&json!("unused"), &json!({}), 1).unwrap(),
        json!({})
    );
}

#[test]
fn question_and_answer_types() {
    assert_eq!(
        jev::noul("한글인가?"),
        json!({"type":"noul", "instructions":"한글인가?"})
    );
    assert_eq!(
        jev::choice("선택", json!({"a":"가", "b":"나"})),
        json!({"type":"choice", "instructions":"선택", "criteria":{"a":"가", "b":"나"}})
    );
    let answers = json!({"a":{"type":"choice","choice":"가","confidence":"0.8"},"b":{"type":"noul","noul":"0.7"}});
    assert_eq!(jev::choice_of(&answers, "a"), (Some("가".into()), 0.8));
    assert_eq!(jev::noul_of(&answers, "b"), Some(0.7));
    assert_eq!(jev::choice_of(&answers, "b"), (None, 0.));
    assert_eq!(
        jev::choice_of(
            &json!({"a":{"type":"choice","choice":"가","confidence":""}}),
            "a"
        ),
        (Some("가".into()), 0.)
    );
    assert_eq!(
        jev::noul_of(&json!({"a":{"type":"noul","noul":" 0.7 "}}), "a"),
        Some(0.7)
    );
}

#[test]
fn keys_never_appear_in_errors() {
    assert!(
        jev::valid_key("synthetic\nsecret")
            .unwrap_err()
            .to_string()
            .contains("헤더로 쓸 수 없는 문자")
    );
    assert_eq!(
        jev::scrub("Bearer synthetic-key-value", "synthetic-key-value"),
        "Bearer <JEV_API_KEY>"
    );
}

fn receive(stream: &mut std::net::TcpStream) -> (String, Vec<u8>) {
    use std::io::Read;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(10)))
        .unwrap();
    let mut bytes = Vec::new();
    let mut one = [0u8; 1];
    while !bytes.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut one).unwrap();
        bytes.push(one[0]);
    }
    let headers = String::from_utf8(bytes).unwrap();
    let length = headers
        .lines()
        .find_map(|s| {
            let (k, v) = s.split_once(':')?;
            k.eq_ignore_ascii_case("content-length")
                .then(|| v.trim().parse::<usize>().unwrap())
        })
        .unwrap();
    let mut body = vec![0; length];
    stream.read_exact(&mut body).unwrap();
    (headers, body)
}
fn respond(stream: &mut std::net::TcpStream, status: u16, body: &str) {
    use std::io::Write;
    write!(
        stream,
        "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
}

#[test]
#[ignore = "차등 검증 전용. 기준 Git 커밋과 Python 3가 필요합니다"]
fn python_request_body_matches() {
    use std::{net::TcpListener, process::Command, time::Duration};
    let temp = tempfile::tempdir().unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let old = Command::new("git")
        .arg("show")
        .arg("9e2bb2ab95d565bc9276556645eded30fba8411d:skills/meta-slide/jev.py")
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(old.status.success());
    std::fs::write(temp.path().join("jev.py"), old.stdout).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let handler = std::thread::spawn(move || {
        let mut bodies = vec![];
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let (headers, body) = receive(&mut stream);
            assert!(
                headers
                    .to_lowercase()
                    .contains("user-agent: jev-client/1.0 (+https://typesafe.ai)")
            );
            bodies.push(body);
            respond(
                &mut stream,
                200,
                "{\"answers\":{\"ok\":{\"type\":\"noul\",\"noul\":0.9}},\"usage\":{\"input_tokens\":7},\"model\":\"test-model\"}",
            );
        }
        bodies
    });
    let script = "import jev,sys;jev.API_URL=sys.argv[1];jev.ask({'text':'한글 /etc/hosts ${jndi:','items':[1,True,None]}, {'ok':jev.noul('한국어인가?')},api_key='synthetic-key',assets={'img':jev.image_asset(b'\\xff\\xff','png')})";
    let python = Command::new("python3")
        .arg("-c")
        .arg(script)
        .arg(&url)
        .current_dir(temp.path())
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
        .unwrap();
    assert!(
        python.status.success(),
        "{}",
        String::from_utf8_lossy(&python.stderr)
    );
    let assets = json!({"img":jev::image_asset(b"\xff\xff","png").unwrap()});
    let mut options = jev::AskOptions::new("synthetic-key", 10);
    options.endpoint = &url;
    options.assets = Some(&assets);
    options.backoff = Duration::ZERO;
    let result = jev::ask_with(
        &json!({"text":"한글 /etc/hosts ${jndi:","items":[1,true,null]}),
        &json!({"ok":jev::noul("한국어인가?")}),
        &options,
    )
    .unwrap();
    assert_eq!(result.usage, json!({"input_tokens":7,"model":"test-model"}));
    let bodies = handler.join().unwrap();
    assert_eq!(bodies[0], bodies[1]);
}

#[test]
fn waf_changes_only_state() {
    use std::{net::TcpListener, time::Duration};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let handler = std::thread::spawn(move || {
        let mut bodies = vec![];
        for status in [403, 200] {
            let (mut stream, _) = listener.accept().unwrap();
            bodies.push(receive(&mut stream).1);
            respond(
                &mut stream,
                status,
                if status == 403 {
                    "<html>blocked"
                } else {
                    "{\"answers\":{}}"
                },
            );
        }
        bodies
    });
    let assets = json!({"img":jev::image_asset(b"\xff\xff","png").unwrap()});
    let mut options = jev::AskOptions::new("synthetic-key", 10);
    options.endpoint = &url;
    options.assets = Some(&assets);
    options.backoff = Duration::ZERO;
    jev::ask_with(
        &json!({"text":"/etc/hosts ${jndi:"}),
        &json!({"ok":jev::noul("/keep/slashes")}),
        &options,
    )
    .unwrap();
    let bodies = handler.join().unwrap();
    let first: serde_json::Value = serde_json::from_slice(&bodies[0]).unwrap();
    let second: serde_json::Value = serde_json::from_slice(&bodies[1]).unwrap();
    assert_eq!(second["state"]["text"], "∕etc∕hosts $ {jndi:");
    assert_eq!(first["questions"], second["questions"]);
    assert_eq!(first["assets"], second["assets"]);
}

#[test]
fn retries_only_transient_http_and_scrubs_echoed_key() {
    use std::{net::TcpListener, time::Duration};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let handler = std::thread::spawn(move || {
        for status in [429, 529, 401] {
            let (mut stream, _) = listener.accept().unwrap();
            receive(&mut stream);
            respond(&mut stream, status, "echo synthetic-secret-token");
        }
    });
    let mut options = jev::AskOptions::new("synthetic-secret-token", 10);
    options.endpoint = &url;
    options.backoff = Duration::ZERO;
    let error = jev::ask_with(&json!("test"), &json!({"ok":jev::noul("test")}), &options)
        .err()
        .unwrap()
        .to_string();
    assert!(error.starts_with("HTTP 401:"));
    assert!(!error.contains("synthetic-secret-token"));
    handler.join().unwrap();
}
