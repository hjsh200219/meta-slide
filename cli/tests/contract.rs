use serde_json::Value;
use std::{fs, path::Path, process::Command};
mod support;

#[test]
fn missing_assets_report_path_and_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("incomplete-plugin");
    let expected = root.join("skills/meta-slide/data");
    for args in [
        &["templates", "--json"][..],
        &["--no-open", "--port", "bad"],
        &["fonts"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_meta-slide"))
            .env("META_SLIDE_ROOT", &root)
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap();
        let error = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(1), "{args:?}: {error}");
        assert!(out.stdout.is_empty());
        assert!(error.contains(&*expected.to_string_lossy()), "{error}");
        assert!(
            error.contains("META_SLIDE_ROOT") && error.contains("bin/meta-slide"),
            "{error}"
        );
    }
}

#[test]
fn versions_agree() {
    let version = env!("CARGO_PKG_VERSION");
    for file in ["plugin", "marketplace"] {
        let v: Value = serde_json::from_str(
            &fs::read_to_string(format!("../.claude-plugin/{file}.json")).unwrap(),
        )
        .unwrap();
        let plugin = if file == "plugin" {
            &v
        } else {
            &v["plugins"][0]
        };
        assert_eq!(plugin["name"], "meta-slide");
        assert_eq!(plugin["version"], version);
    }
}
#[test]
fn cli_contract() {
    let run = |args: &[&str]| support::cli().args(args).output().unwrap();
    let out = run(&["templates", "--json"]);
    assert!(out.status.success());
    let templates: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(templates.as_object().unwrap().len(), 231);
    assert!(templates["broadside"].get("dir").is_none());
    assert_eq!(run(&["unknown"]).status.code(), Some(2));
    assert_eq!(run(&["help"]).status.code(), Some(0));
    assert_eq!(run(&["ig", "없는모양"]).status.code(), Some(1));
    assert!(Path::new("../bin/meta-slide").is_file());
}

#[test]
fn documented_commands_are_dispatched() {
    use std::collections::BTreeSet;
    let docs = [
        "README.md",
        "commands/setup.md",
        "docs/rust-port.md",
        "skills/meta-slide/SKILL.md",
        "skills/meta-slide/data/diagrams/SOURCE.md",
        "skills/meta-slide/data/synopses/README.md",
    ];
    let invocation =
        regex::Regex::new(r#"(?:bin/meta-slide"?|"\$S") +(dev +)?([a-z][a-z0-9_-]*)"#).unwrap();
    let legacy = regex::Regex::new(r"(?i)\b(?:python3?|py)\s+[^\n`]*\.py\b").unwrap();
    let mut examples = BTreeSet::new();
    for path in docs {
        let doc = fs::read_to_string(Path::new("..").join(path)).unwrap();
        assert!(!legacy.is_match(&doc), "{path}");
        for caps in invocation.captures_iter(&doc) {
            examples.insert((caps.get(1).is_some(), caps[2].to_string()));
        }
    }
    let temp = tempfile::tempdir().unwrap();
    let mut seen = BTreeSet::new();
    for (dev, name) in examples {
        let mut command = support::cli();
        command
            .current_dir(temp.path())
            .env("META_SLIDE_HISTORY", temp.path().join("history.jsonl"));
        if dev {
            // No real browser, source assets, network or credential backend in documentation tests.
            command
                .env("META_SLIDE_ROOT", temp.path())
                .env("META_SLIDE_BROWSER", temp.path().join("absent"))
                .arg("dev");
        }
        command.arg(&name);
        if let Some(kind) = name.strip_prefix("verify-") {
            let file = format!("../skills/meta-slide/data/diagrams/examples/example-{kind}.html");
            command.arg(fs::canonicalize(file).unwrap());
        }
        match name.as_str() {
            "pick" | "synopsis" => {
                command.args(["예시", "--no-jev"]);
            }
            "outline" => {
                command.arg("## 개요");
            }
            "new" => {
                command.args(["덱", "--template", "broadside"]);
            }
            "layouts" => {
                command.arg("broadside");
            }
            "setup" => {
                command
                    .arg("--check")
                    .env("JEV_API_KEY", "fixture-only-0123456789");
            }
            "record" => {
                command.args(["덱", "--series", "발표"]);
            }
            _ => {}
        }
        let out = command.output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.code().is_some_and(|n| n == 0 || n == 1),
            "{name} {err}"
        );
        assert!(!err.contains("모르는 자료 명령"), "{name} {err}");
        if (!dev && name != "shots") || name.starts_with("verify-") {
            assert!(out.status.success(), "{name} {err}")
        }
        if name == "shots" {
            assert!(err.contains("사용: shots"))
        }
        seen.insert(name);
    }
    for name in [
        "templates",
        "layouts",
        "colors",
        "fonts",
        "pick",
        "new",
        "synopsis",
        "outline",
        "ig",
        "diagram",
        "shots",
        "record",
        "history",
        "setup",
        "help",
        "build_colors",
        "build_index",
        "build_diagrams",
        "build_infographics",
        "build_thumbs",
        "qa_templates",
        "qa_infographics",
        "verify-waterfall",
        "verify-treemap",
        "verify-slopegraph",
    ] {
        assert!(seen.contains(name), "문서에 실행 예시가 없습니다. {name}");
    }
}
