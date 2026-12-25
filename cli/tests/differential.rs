//! Optional migration suite. The installed plugin never needs the reference interpreter.
use serde_json::Value;
mod support;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

const BASE: &str = "9e2bb2ab95d565bc9276556645eded30fba8411d";
fn reference(path: &str) -> Vec<u8> {
    let out = Command::new("git")
        .args(["show", &format!("{BASE}:skills/meta-slide/{path}")])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git show {path}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
fn files(root: &Path, path: &Path, result: &mut BTreeMap<PathBuf, Vec<u8>>) {
    static DATE: std::sync::LazyLock<regex::bytes::Regex> = std::sync::LazyLock::new(|| {
        regex::bytes::Regex::new(r#""(?:created|at)":\s*"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d[+-]\d{4}""#)
            .unwrap()
    });
    for e in fs::read_dir(path).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files(root, &p, result)
        } else {
            let mut bytes = fs::read(&p).unwrap();
            if p.ends_with("meta-slide.json") || p.ends_with("history.jsonl") {
                bytes = DATE.replace_all(&bytes, b"TIME".as_slice()).into_owned();
            }
            result.insert(p.strip_prefix(root).unwrap().to_owned(), bytes);
        }
    }
}
struct Suite {
    dir: TempDir,
    count: usize,
}
impl Suite {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old");
        fs::create_dir_all(old.join("data/diagrams/verify")).unwrap();
        for f in [
            "slide.py",
            "jev.py",
            "data/diagrams/verify/verify-slopegraph.py",
            "data/diagrams/verify/verify-waterfall.py",
            "data/diagrams/verify/verify-treemap.py",
        ] {
            fs::write(old.join(f), reference(f)).unwrap();
        }
        // Link unchanged plugin assets. The reference's verifier headers must come from Git.
        let data = Path::new("../skills/meta-slide/data")
            .canonicalize()
            .unwrap();
        for sub in ["", "diagrams"] {
            for entry in fs::read_dir(data.join(sub)).unwrap() {
                let p = entry.unwrap().path();
                let dest = old.join("data").join(sub).join(p.file_name().unwrap());
                if dest.exists() {
                    continue;
                }
                #[cfg(unix)]
                std::os::unix::fs::symlink(p, dest).unwrap();
                #[cfg(windows)]
                if p.is_dir() {
                    std::os::windows::fs::symlink_dir(p, dest).unwrap()
                } else {
                    fs::copy(p, dest).unwrap();
                }
            }
        }
        Self { dir, count: 0 }
    }
    fn check(&mut self, args: &[&str]) {
        let work = self.dir.path().join("run");
        let execute = |old: bool| {
            if work.exists() {
                fs::remove_dir_all(&work).unwrap()
            }
            fs::create_dir(&work).unwrap();
            let mut cmd = if old {
                let mut c = Command::new("python3");
                c.arg(self.dir.path().join("old/slide.py"));
                c
            } else {
                support::cli()
            };
            let output = cmd
                .args(args)
                .current_dir(&work)
                .env("HOME", self.dir.path())
                .env_remove("JEV_API_KEY")
                .env("PYTHONHASHSEED", "0")
                .env("PYTHONDONTWRITEBYTECODE", "1")
                .env("META_SLIDE_HISTORY", work.join("history.jsonl"))
                .output()
                .unwrap();
            let mut tree = BTreeMap::new();
            files(&work, &work, &mut tree);
            let guide = |s: Vec<u8>| {
                let s = String::from_utf8(s).unwrap();
                if old {
                    s.replace("python3 ../old/slide.py", "meta-slide")
                        .replace("python3 slide.py", "meta-slide")
                        .replace("slide.py ", "meta-slide ")
                        .replace("python3 scripts/verify-", "meta-slide dev verify-")
                        .replace(".py --all", " --all")
                        .replace(".py skills/", " skills/")
                } else {
                    s
                }
            };
            (
                output.status.code(),
                guide(output.stdout),
                guide(output.stderr),
                tree,
            )
        };
        let (status, out, err, expected) = execute(true);
        let (rc, actual, stderr, tree) = execute(false);
        assert_eq!(status, rc, "{args:?} {err} {stderr}");
        assert_eq!(err, stderr, "{args:?}");
        assert_eq!(out, actual, "{args:?}");
        assert_eq!(
            expected.keys().collect::<Vec<_>>(),
            tree.keys().collect::<Vec<_>>(),
            "{args:?}"
        );
        for (file, left) in expected {
            let right = &tree[&file];
            if left != *right {
                let n = left.iter().zip(right).take_while(|(a, b)| a == b).count();
                let sample = |s: &[u8]| {
                    String::from_utf8_lossy(&s[n.saturating_sub(45)..(n + 90).min(s.len())])
                        .into_owned()
                };
                panic!(
                    "{args:?} {file:?} byte {n}: {:?} != {:?}",
                    sample(&left),
                    sample(right)
                );
            }
        }
        self.count += 1;
    }
}
fn json(path: &str) -> Value {
    serde_json::from_slice(&fs::read(Path::new("../skills/meta-slide/data").join(path)).unwrap())
        .unwrap()
}

#[test]
#[ignore = "requires baseline Git commit and reference interpreter"]
fn catalog_and_decks() {
    let mut suite = Suite::new();
    for args in [
        &["templates"][..],
        &["templates", "--json"],
        &["fonts"],
        &["colors"],
        &["colors", "--scheme", "dark"],
        &["colors", "--mood", "없는색"],
        &["ig"],
        &["ig", "없는모양"],
        &["diagram"],
        &["layouts", "broadside"],
        &["layouts"],
        &["history"],
        &["record"],
        &["new"],
        &["new", "덱", "--template", "없음"],
        &["pick", "한글 제목", "--no-jev", "--json"],
        &["synopsis"],
        &["synopsis", "원고", "--no-jev", "--skeleton", "개요.md"],
        &["outline", "## 한글 가나다라\n- 글\n", "--json"],
    ] {
        suite.check(args);
    }
    for mood in ["blue", "ink", "deep", "black", "soft", "vivid", "mid"] {
        suite.check(&["colors", "--mood", mood]);
    }
    for key in json("infographics/catalog.json")
        .as_object()
        .unwrap()
        .keys()
    {
        suite.check(&["ig", key]);
    }
    for key in json("diagrams/catalog.json").as_object().unwrap().keys() {
        suite.check(&["diagram", key]);
    }
    for entry in fs::read_dir("../skills/meta-slide/data/synopses").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            let syn: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            suite.check(&["synopsis", syn["slug"].as_str().unwrap(), "--json"]);
            suite.check(&[
                "outline",
                syn["example"].as_str().unwrap(),
                "--template",
                "broadside",
                "--json",
            ]);
        }
    }
    println!("목록·전략·개요 {}건", suite.count);
}

#[test]
#[ignore = "requires baseline Git commit and reference interpreter"]
fn all_decks() {
    let templates = json("index.json");
    let fonts = json("fonts.json");
    let colors = json("colors.json");
    let mixes = json("color_mixes.json");
    let fonts: Vec<_> = fonts["fonts"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut ids: Vec<_> = colors["systems"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    ids.extend(
        mixes["mixes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["id"].as_str().unwrap()),
    );
    let mut slugs: Vec<_> = templates.as_object().unwrap().keys().collect();
    slugs.sort();
    assert_eq!((slugs.len(), fonts.len(), ids.len()), (231, 17, 798));
    // Each worker has its own old checkout and a disposable destination reused between runs.
    let completed = std::sync::atomic::AtomicUsize::new(0);
    let workers = std::thread::available_parallelism()
        .map_or(2, usize::from)
        .min(8);
    std::thread::scope(|scope| {
        for worker in 0..workers {
            let (slugs, fonts, ids, completed) = (&slugs, &fonts, &ids, &completed);
            scope.spawn(move || {
                let mut suite = Suite::new();
                for i in (worker..ids.len()).step_by(workers) {
                    suite.check(&[
                        "new",
                        "한글 덱",
                        "--template",
                        slugs[i % slugs.len()],
                        "--color",
                        ids[i],
                        "--title-font",
                        fonts[i % fonts.len()],
                        "--body-font",
                        fonts[(i / fonts.len()) % fonts.len()],
                    ]);
                    let count = completed.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    if count.is_multiple_of(100) {
                        eprintln!("덱 파일 대조 {count}/{}", ids.len());
                    }
                }
            });
        }
    });
    let mut suite = Suite::new();
    suite.check(&["new", "덱", "--template", "broadside", "--brand", "#aa35bc"]);
    assert_eq!(completed.into_inner(), 798);
    println!("덱 799건, 모든 파일 바이트 일치");
}

#[test]
#[ignore = "requires baseline Git commit and reference interpreter"]
fn history_round_trip_and_series_priority() {
    let suite = Suite::new();
    let root = suite.dir.path();
    let dir = root.join("덱");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("meta-slide.json"),r#"{"template":"broadside","title_font":"pretendard","body_font":"noto-sans-kr","color":"financial-dashboard","synopsis":"vc-pitch"}"#).unwrap();
    let log = root.join("history.jsonl");
    let run = |old: bool| {
        let mut results = vec![];
        fs::write(&log, b"broken row\n").unwrap();
        for args in [
            &[
                "record",
                "덱",
                "--series",
                "월간 보고",
                "--title",
                "이력 시험",
            ][..],
            &["history"],
            &[
                "pick",
                "신규",
                "--series",
                "월간 보고",
                "--no-jev",
                "--json",
            ],
            &[
                "synopsis",
                "신규",
                "--series",
                "월간 보고",
                "--no-jev",
                "--json",
            ],
            &[
                "pick",
                "신규",
                "--series",
                "월간 보고",
                "--template",
                "signal",
                "--no-jev",
                "--json",
            ],
        ] {
            let mut cmd = if old {
                let mut cmd = Command::new("python3");
                cmd.arg(root.join("old/slide.py"));
                cmd
            } else {
                support::cli()
            };
            let o = cmd
                .current_dir(root)
                .args(args)
                .env("META_SLIDE_HISTORY", &log)
                .env("HOME", root)
                .env_remove("JEV_API_KEY")
                .output()
                .unwrap();
            assert!(
                o.status.success(),
                "{args:?} {}",
                String::from_utf8_lossy(&o.stderr)
            );
            results.push((
                o.status.code(),
                String::from_utf8(o.stdout).unwrap(),
                String::from_utf8(o.stderr).unwrap(),
            ));
        }
        let times = regex::Regex::new(r"\d{4}-\d\d-\d\dT\d\d:\d\d(:\d\d[+-]\d{4})?").unwrap();
        for (_, out, _) in &mut results {
            *out = times.replace_all(out, "TIME").into_owned()
        }
        (
            results,
            times
                .replace_all(&fs::read_to_string(&log).unwrap(), "TIME")
                .into_owned(),
        )
    };
    assert_eq!(run(true), run(false));
}

#[test]
#[ignore = "requires baseline Git commit and reference interpreter"]
fn colors_builder_preserves_csv_and_json() {
    let td = tempfile::tempdir().unwrap();
    let plugin = td.path();
    let skill = plugin.join("skills/meta-slide");
    fs::create_dir_all(skill.join("data")).unwrap();
    fs::write(skill.join("build_colors.py"), reference("build_colors.py")).unwrap();
    let csv = plugin.join("test.csv");
    let mut input = String::from(
        "Product Type,Primary,On Primary,Secondary,On Secondary,Accent,On Accent,Background,Foreground,Card,Card Foreground,Muted,Muted Foreground,Border,Notes\n",
    );
    for (name, bg) in [
        ("Blue Test", "#101012"),
        ("A/B 한글", "#fdfdfd"),
        ("Invalid", "bad"),
    ] {
        input.push_str(&format!("{name},#aabbcc,#111111,#111111,#ffffff,#345abc,#111111,{bg},#111111,#fefefe,#222222,#9a9a9a,#aaaaaa,\"rgba(0,0,0,0.2)\",\"회색 [제외] 배경, 본문\"\n"));
    }
    fs::write(&csv, input).unwrap();
    let path = skill.join("data/colors.json");
    let run = |mut c: Command| {
        let out = c.arg(&csv).env("META_SLIDE_ROOT", plugin).output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let bytes = fs::read(&path).unwrap();
        fs::remove_file(&path).unwrap();
        (out.status.code(), out.stdout, out.stderr, bytes)
    };
    let mut old = Command::new("python3");
    old.arg(skill.join("build_colors.py"));
    let mut new = Command::new(env!("CARGO_BIN_EXE_meta-slide"));
    new.args(["dev", "build_colors"]);
    assert_eq!(run(old), run(new));
}

#[test]
#[ignore = "requires the baseline browser environment, runs every AntV example twice"]
fn infographic_rendering_and_serialized_catalog() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("skills/meta-slide");
    let ig = path.join("data/infographics");
    fs::create_dir_all(&ig).unwrap();
    for file in [
        "infographic.min.js",
        "icons.js",
        "examples.json",
        "meta-slide-ig.js",
    ] {
        fs::copy(
            root.join("skills/meta-slide/data/infographics").join(file),
            ig.join(file),
        )
        .unwrap();
    }
    for source in ["slide.py", "build_infographics.py", "qa_infographics.py"] {
        fs::write(path.join(source), reference(source)).unwrap();
    }
    let chrome = std::env::var_os("META_SLIDE_BROWSER")
        .unwrap_or_else(|| "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into());
    let python = std::env::var_os("META_SLIDE_BASELINE_PYTHON")
        .unwrap_or_else(|| root.join("_workspace/capture-venv/bin/python").into());
    let baseline = Command::new(python)
        .current_dir(&path)
        .env("HOME", temp.path())
        .arg("-c")
        .arg(
            r#"import sys
from playwright.sync_api import BrowserType
from build_infographics import build_catalog
from qa_infographics import main
launch=BrowserType.launch
BrowserType.launch=lambda b,*a,**kw: launch(b,*a,**kw,executable_path=sys.argv[1])
build_catalog()
main([])"#,
        )
        .arg(&chrome)
        .output()
        .unwrap();
    assert!(
        baseline.status.success(),
        "{}",
        String::from_utf8_lossy(&baseline.stderr)
    );
    let catalog = ig.join("catalog.json");
    let expected = fs::read_to_string(&catalog).unwrap();
    fs::remove_file(&catalog).unwrap();
    let mut stdout = vec![];
    for args in [
        &["dev", "build_infographics", "--catalog"][..],
        &["dev", "qa_infographics"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_meta-slide"))
            .env("META_SLIDE_ROOT", temp.path())
            .env("META_SLIDE_BROWSER", &chrome)
            .env("HOME", temp.path())
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        stdout.extend(out.stdout);
    }
    assert_eq!(baseline.stdout, stdout);
    let actual = fs::read_to_string(&catalog).unwrap();
    let parsed: Value = serde_json::from_str(&actual).unwrap();
    assert_eq!(parsed.as_object().unwrap().len(), 276);
    assert_eq!(parsed, serde_json::from_str::<Value>(&expected).unwrap());
    assert_eq!(expected, actual);
    println!("{}", String::from_utf8(stdout).unwrap());
}
