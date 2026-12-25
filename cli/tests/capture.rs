//! 기준 커밋의 Python 캡처와 설치된 동일 브라우저를 비교한다.
use image::GenericImageView;
mod support;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
const BASE: &str = "9e2bb2ab95d565bc9276556645eded30fba8411d";
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned()
}
fn normalize(v: &mut Value) {
    match v {
        Value::Object(o) => {
            for key in ["deck", "shots", "sheet", "pdf"] {
                o.remove(key);
            }
            for v in o.values_mut() {
                normalize(v);
            }
        }
        Value::Array(a) => {
            for v in a {
                normalize(v);
            }
        }
        _ => {}
    }
}
#[test]
#[ignore = "동일 Chrome과 기준선 Python의 Pillow·Playwright가 필요한 실제 캡처 차등 시험"]
fn screenshots_checks_and_pdf_match_baseline() {
    let root = root();
    fs::create_dir_all(root.join("_workspace")).unwrap();
    let temp = tempfile::Builder::new()
        .prefix("capture-diff-")
        .tempdir_in(root.join("_workspace"))
        .unwrap();
    let old = temp.path().join("old");
    fs::create_dir_all(&old).unwrap();
    for file in ["slide.py", "jev.py", "localnet.py", "serve.py"] {
        let out = Command::new("git")
            .args(["show", &format!("{BASE}:skills/meta-slide/{file}")])
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(out.status.success());
        fs::write(old.join(file), out.stdout).unwrap();
    }
    let fixture = temp.path().join("deck.html");
    fs::write(&fixture,r#"<!doctype html><meta charset="utf-8"><style>html,body{margin:0;background:#fff;color:#111;font-family:Arial,sans-serif}.slide{display:none;position:absolute;inset:0;padding:50px;box-sizing:border-box}.slide.active{display:block}h1{font-size:56px}p{font-size:30px}</style><div class="slide active"><h1>첫 번째 장</h1><p>캡처와 자동 검사</p></div><div class="slide"><h1>두 번째 장</h1><p>화면 크기 1920 × 1080</p></div><div class="slide"><h1>세 번째 장</h1><div style="position:absolute;left:20px;top:300px;font-size:30px">서로 겹치는 본문 글자</div><div style="position:absolute;left:20px;top:300px;font-size:30px">동일한 위치의 본문 글자</div></div><div class="slide" data-ms-appendix><h1>마지막 장</h1><p>검사를 끝내는 요약</p></div><script>let n=0;document.addEventListener('keydown',e=>{if(e.key==='ArrowRight'){let s=document.querySelectorAll('.slide');s[n].classList.remove('active');n=Math.min(n+1,s.length-1);s[n].classList.add('active')}})</script>"#).unwrap();
    let python = std::env::var_os("META_SLIDE_BASELINE_PYTHON").unwrap_or_else(|| {
        root.join("_workspace/capture-venv/bin/python")
            .into_os_string()
    });
    let chrome = std::env::var_os("META_SLIDE_BROWSER")
        .unwrap_or_else(|| "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into());
    let baseline = Command::new(python)
        .arg("-c")
        .arg(
            r#"import sys,json,pathlib
sys.path.insert(0,sys.argv[1]);import slide
from playwright.sync_api import BrowserType
launch=BrowserType.launch
BrowserType.launch=lambda self,*a,**kw: launch(self,*a,**dict(kw,executable_path=sys.argv[5]))
slide.DATA=sys.argv[2];slide.FONTS_PATH=str(pathlib.Path(slide.DATA)/'fonts.json')
print(json.dumps(slide.shots(sys.argv[3],sys.argv[4],pdf=True),ensure_ascii=False))"#,
        )
        .args([
            old.as_os_str(),
            root.join("skills/meta-slide/data").as_os_str(),
            fixture.as_os_str(),
            temp.path().join("python").as_os_str(),
            chrome.as_os_str(),
        ])
        .output()
        .unwrap();
    assert!(
        baseline.status.success(),
        "{}",
        String::from_utf8_lossy(&baseline.stderr)
    );
    let mut py: Value = serde_json::from_slice(&baseline.stdout).unwrap();
    let profiles = temp.path().join("profiles");
    fs::create_dir(&profiles).unwrap();
    let rust = support::cli()
        .env("TMPDIR", &profiles)
        .env("TMP", &profiles)
        .env("TEMP", &profiles)
        .args(["shots"])
        .arg(&fixture)
        .arg("--out")
        .arg(temp.path().join("rust"))
        .args(["--pdf", "--json"])
        .output()
        .unwrap();
    assert!(
        rust.status.success(),
        "{}",
        String::from_utf8_lossy(&rust.stderr)
    );
    let mut rs: Value = serde_json::from_slice(&rust.stdout).unwrap();
    assert_eq!(
        fs::read_dir(&profiles).unwrap().count(),
        0,
        "브라우저 임시 프로필이 남았습니다"
    );
    assert_eq!(rs["shots"].as_array().unwrap().len(), 4);
    assert_eq!(py["shots"].as_array().unwrap().len(), 4);
    let mut stats = vec![];
    for n in 1..=4 {
        let name = format!("slide-{n:02}.png");
        let a = image::open(temp.path().join("python").join(&name))
            .unwrap()
            .into_rgb8();
        let b = image::open(temp.path().join("rust").join(&name))
            .unwrap()
            .into_rgb8();
        assert_eq!(a.dimensions(), (1920, 1080));
        assert_eq!(a.dimensions(), b.dimensions());
        stats.push(image_statistics(&a, &b, &name));
    }
    let a = image::open(temp.path().join("python/sheet.png")).unwrap();
    let b = image::open(temp.path().join("rust/sheet.png")).unwrap();
    assert_eq!(a.width(), 1960);
    assert_eq!(a.dimensions(), b.dimensions());
    stats.push(image_statistics(
        &a.into_rgb8(),
        &b.into_rgb8(),
        "sheet.png",
    ));
    for dir in ["python", "rust"] {
        let info = Command::new("pdfinfo")
            .arg(temp.path().join(dir).join("deck.pdf"))
            .output()
            .unwrap();
        assert!(info.status.success());
        let info = String::from_utf8(info.stdout).unwrap();
        assert!(
            info.lines()
                .any(|l| l.starts_with("Pages:") && l.split_whitespace().last() == Some("4")),
            "{info}"
        );
        assert!(info.contains("960 x 540 pts"), "{info}");
    }
    normalize(&mut py);
    normalize(&mut rs);
    assert_eq!(py, rs, "자동 검사 판정이 다릅니다");
    let result = root.join("_workspace/capture-differential.json");
    fs::write(&result, serde_json::to_vec_pretty(&stats).unwrap()).unwrap();
    eprintln!("{}", serde_json::to_string_pretty(&stats).unwrap());
    assert!(
        stats.iter().all(|s| s["changed_pixels"] == 0),
        "동일 Chrome 캡처의 픽셀 차이"
    );
}

#[test]
fn missing_browser_reports_installation_guidance() {
    let temp = tempfile::tempdir().unwrap();
    let deck = temp.path().join("deck.html");
    fs::write(&deck, "<!doctype html><h1>검사</h1>").unwrap();
    let out = support::cli()
        .arg("shots")
        .arg(&deck)
        .env("META_SLIDE_BROWSER", temp.path().join("missing-browser"))
        .output()
        .unwrap();
    assert!(!out.status.success());
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains("브라우저"), "{error}");
    assert!(error.contains("Chrome"), "{error}");
    assert!(!temp.path().join("shots/slide-01.png").exists());
}

fn image_statistics(a: &image::RgbImage, b: &image::RgbImage, name: &str) -> Value {
    assert_eq!(a.dimensions(), b.dimensions());
    let mut changed = 0u64;
    let mut delta = 0u64;
    let mut max = 0u8;
    for (a, b) in a.pixels().zip(b.pixels()) {
        if a != b {
            changed += 1;
        }
        for (a, b) in a.0.into_iter().zip(b.0) {
            let d = a.abs_diff(b);
            delta += u64::from(d);
            max = max.max(d);
        }
    }
    let pixels = u64::from(a.width()) * u64::from(a.height());
    serde_json::json!({"image":name,"width":a.width(),"height":a.height(),"pixels":pixels,"changed_pixels":changed,"mean_channel_delta":delta as f64/(pixels as f64*3.0),"max_channel_delta":max})
}
