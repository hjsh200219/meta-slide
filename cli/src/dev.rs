use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};
mod assets;
mod constants;
mod qa;
mod verify;
pub fn verify(name: &str, svg: &str) -> Vec<String> {
    verify::check(name, svg)
}
pub fn run(args: &[String]) -> Result<()> {
    let Some((cmd, rest)) = args.split_first() else {
        println!(
            "사용: meta-slide dev <build_colors|build_diagrams|build_index|build_infographics|build_thumbs|qa_templates|qa_infographics|verify-waterfall|verify-slopegraph|verify-treemap> [인자]"
        );
        return Ok(());
    };
    match cmd.as_str() {
        "build_colors" => assets::colors(rest),
        "build_diagrams" => assets::diagrams(rest),
        "build_index" => qa::index(rest),
        "build_infographics" => assets::infographics(rest),
        "build_thumbs" => qa::thumbs(rest),
        "qa_templates" => qa::templates(rest),
        "qa_infographics" => qa::infographics(rest),
        "verify-waterfall" => verify_cli("waterfall", rest),
        "verify-treemap" => verify_cli("treemap", rest),
        "verify-slopegraph" => verify_cli("slopegraph", rest),
        _ => bail!("모르는 자료 명령: {cmd}"),
    }
}
fn pretty(value: &Value) -> String {
    use serde::Serialize;
    let mut bytes = vec![];
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b" ");
    value
        .serialize(&mut serde_json::Serializer::with_formatter(
            &mut bytes, formatter,
        ))
        .expect("JSON");
    String::from_utf8(bytes).expect("UTF-8")
}
fn write(path: &Path, text: &str) -> Result<()> {
    fs::write(path, text).with_context(|| format!("{} 쓰기", path.display()))
}
fn read_json(path: &Path) -> Result<Value> {
    Ok(serde_json::from_str(&crate::read(path)?)?)
}
fn order(value: Value) -> Value {
    let Some(obj) = value.as_object() else {
        return value;
    };
    let sorted: BTreeMap<_, _> = obj.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    serde_json::to_value(sorted).expect("JSON")
}
fn only(args: &[String]) -> Vec<&str> {
    args.iter()
        .filter(|s| !s.starts_with("--") && !s.chars().all(|c| c.is_ascii_digit()))
        .map(String::as_str)
        .collect()
}
fn verify_cli(name: &str, args: &[String]) -> Result<()> {
    if args.is_empty() || args.iter().any(|s| ["--help", "-h"].contains(&s.as_str())) {
        println!("사용: meta-slide dev verify-{name} [--all] <HTML 파일 ...>");
        return if args.is_empty() {
            Err(crate::exit(2))
        } else {
            Ok(())
        };
    }
    let paths: Vec<PathBuf> = if args.iter().any(|s| s == "--all") {
        // Retain the original copied verifier's asset lookup, including an
        // empty --all result when that upstream repository layout is absent.
        let mut paths: Vec<_> =
            fs::read_dir(crate::data().join("diagrams/skills/diagram-design/assets"))
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name().and_then(|s| s.to_str()).is_some_and(|s| {
                        s.starts_with(&if name == "slopegraph" {
                            "example-".to_owned()
                        } else {
                            format!("example-{name}")
                        }) && s.ends_with(".html")
                    })
                })
                .collect();
        paths.sort();
        paths
    } else {
        args.iter().map(PathBuf::from).collect()
    };
    if name == "waterfall" && args.iter().any(|s| s == "--all") && paths.is_empty() {
        println!("FAIL waterfall: --all found no example-waterfall*.html under the skill assets");
        return Err(crate::exit(2));
    }
    let mut all = vec![];
    let mut checked = 0;
    let mut skipped = 0;
    for path in &paths {
        if !path.is_file() {
            if name == "waterfall" {
                println!("FAIL {}: no such file", path.display());
                all.push(String::new());
                continue;
            }
            if name == "slopegraph" {
                eprintln!("error: {} is not a readable file", path.display());
            } else {
                eprintln!("error: {} does not exist", path.display());
            }
            return Err(crate::exit(2));
        }
        let source = crate::read(path)?;
        let mut findings = verify(name, &source);
        if name == "slopegraph"
            && !verify::in_scope(
                &path.file_name().unwrap_or_default().to_string_lossy(),
                &source,
            )
        {
            skipped += 1;
            continue;
        }
        checked += 1;
        if name == "waterfall" {
            if findings.is_empty() {
                println!("OK {}", path.display())
            } else {
                println!("FAIL {}", path.display());
                for f in &findings {
                    println!("  - {f}");
                }
            }
        } else {
            let old = format!("{name}.html");
            let filename = path.file_name().unwrap().to_string_lossy();
            for f in &mut findings {
                *f = f.replace(&old, &filename);
                println!("{f}");
            }
        }
        all.extend(findings);
    }
    let tail = if skipped > 0 {
        format!(" ({skipped} file(s) skipped as out of scope)")
    } else {
        String::new()
    };
    if !all.is_empty() {
        if name != "waterfall" {
            println!(
                "\n{} {name} finding(s) across {checked} file(s).{tail}",
                all.len()
            );
        }
        return Err(crate::exit(1));
    }
    match name {
        "waterfall" => println!(
            "OK waterfall: {} file(s) conserve the running total and draw it where they claim",
            paths.len()
        ),
        "treemap" => println!(
            "OK treemap: {checked} file(s), area matches labels and every label/marker fits its cell"
        ),
        _ if checked == 0 => println!("OK slopegraph: no slopegraph found to check{tail}"),
        _ => println!(
            "OK slopegraph: {checked} file(s), one shared scale on both axes, no transforms on verified geometry, and every printed value, name and caption bound to what it describes{tail}"
        ),
    };
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    fn waterfall_deck_colors_hangul_and_conservation() {
        let svg = |end| {
            format!(
                r#"<svg viewBox="0 0 600 340"><rect x="60" y="200" width="100" height="100" fill="currentColor" stroke="currentColor" data-role="total" data-value="10" data-name="시작"/><text x="110" y="192" font-size="24" text-anchor="middle">10</text><line x1="160" y1="200" x2="200" y2="200" stroke="currentColor" data-carry="10"/><rect x="200" y="150" width="100" height="50" fill="var(--ms-ig-1)" stroke="var(--ms-ig-1)" data-role="delta" data-value="+5" data-name="신규"/><text x="250" y="142" font-size="24" text-anchor="middle">+5</text><line x1="300" y1="150" x2="340" y2="150" stroke="currentColor" data-carry="15"/><rect x="340" y="150" width="100" height="150" fill="currentColor" stroke="currentColor" data-role="total" data-value="{end}" data-name="끝"/><text x="390" y="142" font-size="24" text-anchor="middle">{end}</text></svg>"#
            )
        };
        assert!(super::verify("waterfall", &svg(15)).is_empty());
        let bad = super::verify("waterfall", &svg(16));
        assert!(bad.iter().any(|s| s.contains("conserve")), "{bad:?}");
        assert!(super::verify("venn", "<svg></svg>").is_empty());
    }
    #[test]
    fn waterfall_rejects_missing_contract() {
        assert_eq!(
            super::verify("waterfall", "<svg></svg>"),
            vec!["no bars declare data-role/data-value; the waterfall data contract is missing"]
        );
    }
    #[test]
    fn all_shipped_numeric_examples_are_checked() {
        for name in ["waterfall", "treemap", "slopegraph"] {
            let source =
                crate::read(&crate::data().join(format!("diagrams/examples/example-{name}.html")))
                    .unwrap();
            let findings = super::verify(name, &source);
            assert!(findings.is_empty(), "{name}: {findings:?}");
        }
    }
}
