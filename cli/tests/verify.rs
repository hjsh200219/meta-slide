use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
const BASE: &str = "9e2bb2ab95d565bc9276556645eded30fba8411d";
fn python() -> Command {
    Command::new(if cfg!(windows) { "python" } else { "python3" })
}
fn output(out: Output) -> (Option<i32>, String, String) {
    (
        out.status.code(),
        String::from_utf8(out.stdout).unwrap().replace("\r\n", "\n"),
        String::from_utf8(out.stderr).unwrap().replace("\r\n", "\n"),
    )
}
#[test]
#[ignore = "기준 Git 커밋과 Python이 필요한 차등 시험"]
fn numeric_verifiers_match_original_on_clean_and_corrupt_diagrams() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let td = tempfile::tempdir().unwrap();
    let mut total = 0;
    let carry_re = regex::Regex::new(r"<line[^>]+data-carry[^>]+/>").unwrap();
    for name in ["waterfall", "treemap", "slopegraph"] {
        let script = td.path().join(format!("verify-{name}.py"));
        let old = Command::new("git")
            .current_dir(&root)
            .args([
                "show",
                &format!("{BASE}:skills/meta-slide/data/diagrams/verify/verify-{name}.py"),
            ])
            .output()
            .unwrap();
        assert!(old.status.success());
        fs::write(&script, old.stdout).unwrap();
        let raw = fs::read_to_string(root.join(format!(
            "skills/meta-slide/data/diagrams/examples/example-{name}.html"
        )))
        .unwrap();
        let mut cases = vec![("clean", raw.clone())];
        match name {
            "waterfall" => {
                for (label, a, b) in [
                    ("conservation", "data-value=\"236\"", "data-value=\"237\""),
                    ("missing-sign", "data-value=\"+64\"", "data-value=\"64\""),
                    ("missing-carry", "data-carry=", "unbound-carry="),
                    ("scale", "height=\"228\"", "height=\"208\""),
                    ("nonfinite", "data-value=\"236\"", "data-value=\"nan\""),
                    (
                        "entity-number",
                        "data-value=\"236\"",
                        "data-value=\"&#50;36\"",
                    ),
                ] {
                    cases.push((label, raw.replace(a, b)));
                }
            }
            "treemap" => {
                for (label, a, b) in [
                    (
                        "missing-share",
                        "data-share=\"0.56\"",
                        "unbound-share=\"0.56\"",
                    ),
                    ("false-area", "data-share=\"0.56\"", "data-share=\"1.56\""),
                    ("marker-overflow", "cx=\"948\"", "cx=\"942\""),
                    (
                        "label-overflow",
                        ">Europe<",
                        ">한글한글한글한글한글한글한글한글<",
                    ),
                    ("nonfinite", "data-share=\"0.56\"", "data-share=\"nan\""),
                    ("bad-percent", ">0.75B · 9%<", ">0.75B · 9% 15%<"),
                    (
                        "attribute-case",
                        "data-share=\"0.56\"",
                        "DATA-SHARE=\"0.56\"",
                    ),
                ] {
                    cases.push((label, raw.replace(a, b)));
                }
            }
            _ => {
                for (label, a, b) in [
                    ("value", "data-to=\"431\"", "data-to=\"432\""),
                    ("axis", "x2=\"680\"", "x2=\"690\""),
                    ("missing-value", ">431<", ">432<"),
                    ("unbound-caption", "data-state=", "unbound-state="),
                    (
                        "transform",
                        "data-series=\"Recommender\" data-from",
                        "style=\"/**/translate:80px 0\" data-series=\"Recommender\" data-from",
                    ),
                    (
                        "duplicate-attribute",
                        "data-to=\"431\"",
                        "data-to=\"999\" data-to=\"431\"",
                    ),
                    ("malformed", "data-to=\"431\"", "data-to=\"431"),
                ] {
                    cases.push((label, raw.replace(a, b)));
                }
            }
        }
        if name == "waterfall" {
            let carry = carry_re.find(&raw).unwrap().as_str();
            cases.push((
                "duplicate-carry",
                raw.replacen(carry, &format!("{carry}{carry}"), 1),
            ));
        }
        for (label, source) in cases {
            if label != "clean" {
                assert_ne!(raw, source, "{name}/{label} fixture did not change");
            }
            let path = td.path().join(format!("example-{name}-{label}.html"));
            fs::write(&path, source).unwrap();
            let old = output(python().arg("-I").arg(&script).arg(&path).output().unwrap());
            let new = output(
                Command::new(env!("CARGO_BIN_EXE_meta-slide"))
                    .env("META_SLIDE_ROOT", &root)
                    .args(["dev", &format!("verify-{name}")])
                    .arg(&path)
                    .output()
                    .unwrap(),
            );
            assert_eq!(old, new, "{name}/{label}");
            total += 1;
        }
        let old = output(
            python()
                .arg("-I")
                .arg(&script)
                .arg("--all")
                .output()
                .unwrap(),
        );
        let new = output(
            Command::new(env!("CARGO_BIN_EXE_meta-slide"))
                .env("META_SLIDE_ROOT", &root)
                .args(["dev", &format!("verify-{name}"), "--all"])
                .output()
                .unwrap(),
        );
        assert_eq!(old, new, "{name}/--all");
        total += 1;
        if name == "slopegraph" {
            let path = td.path().join("other.html");
            fs::write(&path,"<svg><title>Other chart</title><path data-series='A'/><!-- <line data-series='ignored'> --></svg>").unwrap();
            let old = output(python().arg("-I").arg(&script).arg(&path).output().unwrap());
            let new = output(
                Command::new(env!("CARGO_BIN_EXE_meta-slide"))
                    .env("META_SLIDE_ROOT", &root)
                    .args(["dev", "verify-slopegraph"])
                    .arg(&path)
                    .output()
                    .unwrap(),
            );
            assert_eq!(old, new, "slopegraph/out-of-scope");
            total += 1;
        }
    }
    assert_eq!(total, 28);
    eprintln!("수치 도식 차등 시험 {total}입력, 차이 0");
}

#[test]
#[ignore = "동일 Chrome과 Python Pillow·Playwright가 필요한 썸네일 차등 시험"]
fn regenerated_thumbnail_matches_size_and_reports_pixel_difference() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let temp = tempfile::tempdir().unwrap();
    let old = temp.path().join("old");
    fs::create_dir_all(&old).unwrap();
    for file in ["slide.py", "build_thumbs.py"] {
        let source = Command::new("git")
            .current_dir(&root)
            .args(["show", &format!("{BASE}:skills/meta-slide/{file}")])
            .output()
            .unwrap();
        assert!(source.status.success());
        fs::write(old.join(file), source.stdout).unwrap();
    }
    let plugin = temp.path().join("plugin");
    let data = plugin.join("skills/meta-slide/data");
    let template = data.join("templates/fixture");
    fs::create_dir_all(&template).unwrap();
    fs::write(template.join("template.json"), r#"{"name":"Fixture"}"#).unwrap();
    fs::write(template.join("template.html"),r#"<!doctype html><style>html,body{margin:0;width:100%;height:100%;background:#f7f1e7}div{position:absolute;left:60px;top:50px;width:1100px;height:700px;background:linear-gradient(120deg,#2563eb,#f27a4f);border-radius:70px}span{position:absolute;left:500px;top:400px;width:800px;height:500px;background:#172b4d;transform:rotate(-8deg)}</style><div></div><span></span>"#).unwrap();
    let pyout = temp.path().join("python-thumbs");
    fs::create_dir_all(&pyout).unwrap();
    let python = std::env::var_os("META_SLIDE_BASELINE_PYTHON").unwrap_or_else(|| {
        root.join("_workspace/capture-venv/bin/python")
            .into_os_string()
    });
    let chrome = std::env::var_os("META_SLIDE_BROWSER")
        .unwrap_or_else(|| "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into());
    let result = Command::new(python)
        .arg("-c")
        .arg(
            r#"import sys
sys.path.insert(0,sys.argv[1]);import build_thumbs
from playwright.sync_api import BrowserType
launch=BrowserType.launch
BrowserType.launch=lambda self,*a,**kw: launch(self,*a,**dict(kw,executable_path=sys.argv[4]))
build_thumbs.OUT=sys.argv[3]
r=build_thumbs.one(('fixture',sys.argv[2]));print(r);assert isinstance(r[1],int),r
"#,
        )
        .args([
            old.as_os_str(),
            template.join("template.html").as_os_str(),
            pyout.as_os_str(),
            chrome.as_os_str(),
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let result = Command::new(env!("CARGO_BIN_EXE_meta-slide"))
        .env("META_SLIDE_ROOT", &plugin)
        .args(["dev", "build_thumbs", "fixture", "--workers", "1"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let expected = image::open(pyout.join("fixture.jpg")).unwrap().to_rgb8();
    let actual = image::open(data.join("thumbs/fixture.jpg"))
        .unwrap()
        .to_rgb8();
    assert_eq!(expected.dimensions(), (480, 270));
    assert_eq!(actual.dimensions(), expected.dimensions());
    let mut changed = 0u64;
    let mut total = 0u64;
    let mut maximum = 0u8;
    for (a, b) in expected.pixels().zip(actual.pixels()) {
        let mut differs = false;
        for (x, y) in a.0.iter().zip(b.0) {
            let delta = x.abs_diff(y);
            total += u64::from(delta);
            maximum = maximum.max(delta);
            differs |= delta != 0;
        }
        changed += u64::from(differs);
    }
    eprintln!(
        "썸네일 차등 1입력, 480×270, 변경 픽셀 {changed}/129600, 평균 채널 차이 {:.6}, 최대 {maximum}",
        total as f64 / (129600.0 * 3.0)
    );
}

#[test]
fn rebuilding_diagrams_copies_assets_and_keeps_rust_verifier_contracts() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source");
    let skill = source.join("skills/diagram-design");
    for dir in [
        skill.join("references"),
        skill.join("assets"),
        source.join("scripts"),
    ] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(skill.join("SKILL.md"), "---\nversion: \"2.6\"\n---\n").unwrap();
    fs::write(source.join("LICENSE"), "MIT fixture license\n").unwrap();
    let data = root.join("skills/meta-slide/data/diagrams");
    let cat: serde_json::Value =
        serde_json::from_slice(&fs::read(data.join("catalog.json")).unwrap()).unwrap();
    for (name, v) in cat.as_object().unwrap() {
        let doc = v["doc"].as_str().unwrap();
        fs::copy(
            data.join("types").join(doc),
            skill.join("references").join(doc),
        )
        .unwrap();
        let example = v["example"].as_str().unwrap();
        fs::copy(
            data.join("examples").join(example),
            skill.join("assets").join(example),
        )
        .unwrap();
        if !v["verify"].is_null() {
            fs::write(source.join(format!("scripts/verify-{name}.py")),format!("\"\"\"Fixture verifier.\nUsage:\n    python3 scripts/verify-{name}.py --all\n\"\"\"\n")).unwrap();
        }
    }
    let plugin = temp.path().join("plugin");
    let result = Command::new(env!("CARGO_BIN_EXE_meta-slide"))
        .env("META_SLIDE_ROOT", &plugin)
        .args(["dev", "build_diagrams"])
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let out = plugin.join("skills/meta-slide/data/diagrams");
    let built: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("catalog.json")).unwrap()).unwrap();
    assert_eq!(built.as_object().unwrap().len(), 10);
    let mut verifiers = 0;
    for (name, v) in built.as_object().unwrap() {
        let doc = v["doc"].as_str().unwrap();
        assert_eq!(
            fs::read(out.join("types").join(doc)).unwrap(),
            fs::read(data.join("types").join(doc)).unwrap()
        );
        let example = v["example"].as_str().unwrap();
        assert_eq!(
            fs::read(out.join("examples").join(example)).unwrap(),
            fs::read(data.join("examples").join(example)).unwrap()
        );
        if let Some(verifier) = v["verify"].as_str() {
            assert!(verifier.ends_with(".txt"));
            let text = fs::read_to_string(out.join("verify").join(verifier)).unwrap();
            assert!(text.contains(&format!("meta-slide dev verify-{name} --all")));
            assert!(!text.contains(".py"));
            verifiers += 1;
        }
    }
    assert_eq!(verifiers, 3);
    assert!(
        fs::read_dir(out.join("verify"))
            .unwrap()
            .all(|e| e.unwrap().path().extension().unwrap() == "txt")
    );
}
