mod catalog;
mod choice;
mod deck;
mod dev;
mod gallery;
mod shots;
use anyhow::{Context, Result};
use catalog::*;
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[cfg(test)]
fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("cli is inside the plugin")
        .join("skills/meta-slide/data")
}

#[cfg(not(test))]
fn data() -> PathBuf {
    // Cached binaries and locally built binaries share the plugin's on-disk assets.
    env::var_os("META_SLIDE_ROOT")
        .map(PathBuf::from)
        .or_else(|| {
            env::current_exe()
                .ok()?
                .ancestors()
                .find(|p| p.join(".claude-plugin/plugin.json").is_file())
                .map(Path::to_owned)
        })
        .unwrap_or_else(|| env::current_dir().unwrap_or_default())
        .join("skills/meta-slide/data")
}
fn read(path: &Path) -> Result<String> {
    let bytes =
        fs::read(path).with_context(|| format!("{} 파일을 읽지 못했습니다", path.display()))?;
    Ok(String::from_utf8_lossy(&bytes)
        .replace("\r\n", "\n")
        .replace('\r', "\n"))
}
fn load(file: &str) -> Result<Value> {
    serde_json::from_str(&read(&data().join(file))?).with_context(|| format!("{file} JSON 오류"))
}
// Round the original binary value once. Scaling first can manufacture a tie (2.675 * 100).
fn round(value: f64, places: usize) -> f64 {
    format!("{value:.places$}")
        .parse()
        .expect("formatted float")
}
#[test]
fn decimal_rounding_preserves_binary_ties() {
    assert_eq!(round(2.675, 2), 2.67);
    assert_eq!(round(1.125, 2), 1.12);
    assert_eq!(round(0.0625, 3), 0.062);
    assert_eq!(round(-0.1875, 3), -0.188);
}
fn opt<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].as_str())
}
fn positional(args: &[String]) -> Vec<&str> {
    let mut it = args.iter().map(String::as_str);
    let mut out = vec![];
    while let Some(arg) = it.next() {
        match arg {
            "--json" | "--jev" | "--no-jev" | "--pdf" | "--force" | "--all" | "--ko-sample" => (),
            s if s.starts_with("--") => {
                it.next();
            }
            s => out.push(s),
        }
    }
    out
}
// Preserve insertion order, Unicode and the spaces used by json.dumps in JSONL files.
fn dump(v: &Value, pretty: bool) -> String {
    if pretty {
        return serde_json::to_string_pretty(v).unwrap();
    }
    meta_common::jev::python_json(v)
}
#[derive(Debug)]
struct Exit(i32);
impl std::fmt::Display for Exit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "종료 코드 {}", self.0)
    }
}
impl std::error::Error for Exit {}
fn exit(code: i32) -> anyhow::Error {
    Exit(code).into()
}
fn run(args: &[String]) -> Result<i32> {
    let name = args.first().map(String::as_str).unwrap_or("");
    let gallery = name.is_empty() || (name.starts_with("--") && name != "--help");
    if gallery
        || matches!(
            name,
            "new"
                | "shots"
                | "synopsis"
                | "outline"
                | "pick"
                | "templates"
                | "layouts"
                | "colors"
                | "fonts"
                | "ig"
                | "diagram"
        )
        || (name == "dev"
            && matches!(
                args.get(1).map(String::as_str),
                Some("build_index" | "build_thumbs" | "qa_templates" | "qa_infographics")
            ))
    {
        let dir = data();
        anyhow::ensure!(
            dir.is_dir(),
            "자료 폴더를 찾을 수 없습니다: {}\n플러그인의 bin/meta-slide로 실행하거나 META_SLIDE_ROOT를 플러그인 루트로 지정하세요.",
            dir.display()
        );
    }
    let Some((cmd, tail)) = args.split_first() else {
        gallery::run(args)?;
        return Ok(0);
    };
    match cmd.as_str() {
        "setup" => return meta_common::setup::run_code("meta-slide", tail),
        "dev" => dev::run(tail)?,
        "new" => deck::new(tail)?,
        "shots" => shots::run(tail)?,
        "synopsis" => choice::synopsis(tail)?,
        "outline" => choice::outline(tail)?,
        "pick" => choice::pick(tail)?,
        "templates" | "layouts" | "colors" | "fonts" | "ig" | "diagram" | "history" | "record" => {
            catalog::run(cmd, tail)?
        }
        "help" | "-h" | "--help" => print!("{}", include_str!("contracts/help.txt")),
        s if s.starts_with("--") => gallery::run(args)?,
        _ => {
            print!("{}", include_str!("contracts/help.txt"));
            return Ok(2);
        }
    }
    Ok(0)
}
fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let code = match run(&args) {
        Ok(n) => n,
        Err(e) => {
            if let Some(status) = e.downcast_ref::<Exit>() {
                status.0
            } else {
                eprintln!("{e:#}");
                1
            }
        }
    };
    std::process::exit(code)
}
fn absolute(path: &Path) -> Result<std::path::PathBuf> {
    let mut out = std::path::PathBuf::new();
    for component in std::path::absolute(path)?.components() {
        match component {
            std::path::Component::CurDir => (),
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    Ok(out)
}
