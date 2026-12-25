//! Plugin-specific gallery data and routes. Listener/account policy lives in meta-common.
use anyhow::{Context, Result, anyhow};
use meta_common::server::{self, Config, HttpResponse};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const PAGE: &str = include_str!("gallery/page.html");
const SYN_FIELDS: &[&str] = &[
    "slug",
    "name",
    "name_ko",
    "family",
    "tagline_ko",
    "best_for_ko",
    "avoid_for_ko",
    "signals_ko",
    "audience_ko",
    "headline_style",
    "beats",
    "rules_ko",
    "knobs",
    "layout_prefer",
    "template_hints",
    "source_ko",
    "example",
    "inspired_by",
];
static BUILD_LOCK: Mutex<()> = Mutex::new(());

fn list(value: &Value) -> Value {
    if value.is_null() || value == "" || value == false || value == 0 {
        return json!([]);
    }
    let text = |v: &Value| {
        v.as_str().map(str::to_string).unwrap_or_else(|| {
            if v.is_null() {
                "None".into()
            } else if v == true {
                "True".into()
            } else if v == false {
                "False".into()
            } else {
                v.to_string()
            }
        })
    };
    Value::Array(if let Some(values) = value.as_array() {
        values.iter().map(|v| Value::String(text(v))).collect()
    } else {
        vec![Value::String(text(value))]
    })
}
fn source(template: &Value) -> Value {
    if template["house"] == true {
        return json!("사내 키노트 기반");
    }
    let value = &template["source"];
    if value.is_object() {
        value.get("repo").cloned().unwrap_or(json!(""))
    } else if value.is_null() || value == "" {
        json!("zarazhangrui/beautiful-html-templates")
    } else {
        value.clone()
    }
}
fn or<'a>(value: &'a Value, fallback: &'a Value) -> &'a Value {
    if value.is_null() || value == "" || value == false || value == 0 {
        fallback
    } else {
        value
    }
}

pub fn gallery_data() -> Result<Value> {
    let templates = crate::templates()?;
    let mut rows = Vec::new();
    for (slug, template) in templates
        .as_object()
        .context("템플릿 목록이 객체가 아닙니다")?
    {
        let mut kinds = Map::new();
        for layout in template["layouts"].as_array().into_iter().flatten() {
            if let Some(key) = layout["layout"].as_str() {
                let count = kinds.get(key).and_then(Value::as_u64).unwrap_or(0);
                kinds.insert(key.into(), json!(count + 1));
            }
        }
        let palette: Map<String, Value> = template["palette"]
            .as_object()
            .into_iter()
            .flat_map(|m| m.iter())
            .filter(|(_, value)| value.as_str().is_some_and(|s| s.starts_with('#')))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let path = Path::new(template["dir"].as_str().context("템플릿 폴더가 없습니다")?)
            .join("template.html");
        let data = crate::data();
        let path = path
            .strip_prefix(&data)
            .context("템플릿 폴더가 자료 폴더 밖에 있습니다")?
            .to_string_lossy()
            .replace('\\', "/");
        rows.push(json!({
            "slug":slug, "name":template.get("name").cloned().unwrap_or(json!(slug)), "tagline":template.get("tagline").cloned().unwrap_or(json!("")),
            "mood":list(&template["mood"]), "scheme":or(&template["scheme"], &json!("")), "house":template["house"] == true,
            "best_for":list(&template["best_for"]), "avoid_for":list(&template["avoid_for"]), "palette":palette,
            "typography":if template["typography"].is_object(){template["typography"].clone()}else{json!({})}, "source":source(template),
            "slides":or(&template["slide_total"], or(&template["slide_count"], &json!(0))), "kinds":kinds,
            "path":path, "thumb":data.join("thumbs").join(format!("{slug}.jpg")).exists()
        }));
    }
    let catalog = crate::load("infographics/catalog.json")?;
    let families = crate::ig_families(&catalog, true, None);
    let mut igs = Vec::new();
    for (family, group) in families
        .as_object()
        .context("인포그래픽 계열이 객체가 아닙니다")?
    {
        for name in group["names"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            igs.push(json!({"name":name,"family":family,"desc":catalog[name].get("desc").cloned().unwrap_or(json!("")),"src":crate::ig_example(name, &catalog)?}));
        }
    }
    let with_ids = |values: Value| -> Result<Value> {
        Ok(Value::Array(
            values
                .as_object()
                .context("자료 목록이 객체가 아닙니다")?
                .iter()
                .map(|(key, value)| {
                    let mut row = Map::new();
                    row.insert("id".into(), json!(key));
                    if let Some(values) = value.as_object() {
                        row.extend(values.clone());
                    }
                    Value::Object(row)
                })
                .collect(),
        ))
    };
    let colors = with_ids(crate::deck::colors()?)?;
    let fonts = with_ids(crate::fonts()?)?;
    let layouts: Map<String, Value> = crate::layouts()
        .as_object()
        .context("레이아웃 목록이 객체가 아닙니다")?
        .iter()
        .map(|(key, value)| {
            (
                key.clone(),
                json!(
                    value
                        .as_str()
                        .unwrap_or("")
                        .split(" — ")
                        .next()
                        .unwrap_or("")
                ),
            )
        })
        .collect();
    let synopses = crate::synopses()?;
    let synopses: Vec<Value> = synopses
        .as_object()
        .context("시놉시스 목록이 객체가 아닙니다")?
        .values()
        .map(|synopsis| {
            Value::Object(
                SYN_FIELDS
                    .iter()
                    .map(|field| {
                        (
                            (*field).into(),
                            synopsis.get(*field).cloned().unwrap_or(Value::Null),
                        )
                    })
                    .collect(),
            )
        })
        .collect();
    Ok(
        json!({"templates":rows,"igs":igs,"colors":colors,"fonts":fonts,"layouts":layouts,"synopses":synopses}),
    )
}

pub fn build(out: &Path) -> Result<PathBuf> {
    let value = gallery_data()?;
    let links = value["fonts"]
        .as_array()
        .context("서체 목록이 배열이 아닙니다")?
        .iter()
        .filter_map(|font| font["css"].as_str())
        .filter(|s| !s.is_empty())
        .map(|css| format!("<link rel=\"stylesheet\" href=\"{css}\">"))
        .collect::<Vec<_>>()
        .join("\n");
    let html = PAGE
        .replace(
            "/*DATA*/",
            &crate::dump(&value, false).replace("</", "<\\/"),
        )
        .replace("<!--FONTS-->", &links);
    fs::create_dir_all(out)?;
    let path = out.join("index.html");
    fs::write(&path, html)?;
    Ok(path)
}

fn preview(slug: &str, root: &Path) -> Result<PathBuf> {
    let dest = root.join("preview").join(slug);
    ensure_cache_path(root, &dest)?;
    if !dest.join("deck.html").exists() {
        let _guard = BUILD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        ensure_cache_tree(root, &dest)?;
        crate::deck::new_quiet(&[
            dest.to_string_lossy().into_owned(),
            "--template".into(),
            slug.into(),
            "--force".into(),
        ])?;
    }
    Ok(dest)
}

fn ensure_cache_path(root: &Path, path: &Path) -> Result<()> {
    let root = root.canonicalize()?;
    let mut existing = path.to_path_buf();
    while existing.symlink_metadata().is_err() {
        if !existing.pop() {
            return Err(anyhow!("캐시 경로가 갤러리 폴더 밖에 있습니다"));
        }
    }
    if !existing.canonicalize()?.starts_with(root) {
        return Err(anyhow!("캐시 경로가 갤러리 폴더 밖에 있습니다"));
    }
    Ok(())
}

fn ensure_cache_tree(root: &Path, path: &Path) -> Result<()> {
    ensure_cache_path(root, path)?;
    if path.is_dir() && !path.is_symlink() {
        for entry in fs::read_dir(path)? {
            ensure_cache_tree(root, &entry?.path())?;
        }
    }
    Ok(())
}

pub fn route(root: &Path, target: &str) -> HttpResponse {
    let parts = match server::path_parts(target) {
        Ok(parts) => parts,
        Err(_) => return HttpResponse::error(403, "Invalid local path"),
    };
    if parts.first().is_some_and(|p| p == "data") {
        return server::static_file(&crate::data(), &parts[1..], target);
    }
    if parts.first().is_some_and(|p| p == "preview") && parts.len() >= 2 {
        let slug = &parts[1];
        if !crate::templates().is_ok_and(|v| v.get(slug).is_some()) {
            return HttpResponse::error(404, "File not found");
        }
        return match preview(slug, root) {
            Ok(dest) => {
                let relative = if parts.len() > 2 {
                    parts[2..].to_vec()
                } else {
                    vec!["deck.html".into()]
                };
                // Preview cache directories themselves must remain within the configured cache.
                let cache = root.canonicalize();
                if !cache.is_ok_and(|base| dest.canonicalize().is_ok_and(|p| p.starts_with(base))) {
                    return HttpResponse::error(403, "Invalid local path");
                }
                server::static_file(&dest, &relative, target)
            }
            Err(_) => HttpResponse::error(500, "Preview generation failed"),
        };
    }
    let gallery = root.join("gallery");
    if ensure_cache_path(root, &gallery).is_err() {
        return HttpResponse::error(403, "Invalid local path");
    }
    server::static_file(&gallery, &parts, target)
}

pub fn run(args: &[String]) -> Result<()> {
    let default_root = server::home()?.join(".cache/meta-slide");
    let root = server::expand_home(Path::new(
        crate::opt(args, "--out").unwrap_or(
            default_root
                .to_str()
                .context("캐시 경로를 읽을 수 없습니다")?,
        ),
    ))?;
    fs::create_dir_all(&root)?;
    ensure_cache_path(&root, &root.join("gallery"))?;
    ensure_cache_path(&root, &root.join("gallery/index.html"))?;
    build(&root.join("gallery"))?;
    let port = crate::opt(args, "--port")
        .unwrap_or("8766")
        .parse::<u16>()
        .context("포트는 0~65535 정수여야 합니다")?;
    let mut config = Config::new("meta-slide", root.clone(), port);
    config.local = args.iter().any(|arg| arg == "--local");
    config.open = !args.iter().any(|arg| arg == "--no-open");
    config
        .process_markers
        .extend(["slide.py".into(), "motion.py".into(), "meta-motion".into()]);
    config.browser_pairing =
        Some(server::home()?.join("workspace/_vault/skills/bizmonitor/local-browser.json"));
    server::run(config, Arc::new(move |target| route(&root, target)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    fn temp() -> PathBuf {
        tempfile::Builder::new()
            .prefix("meta-gallery-")
            .tempdir()
            .unwrap()
            .keep()
    }
    #[test]
    fn build_page_contains_every_gallery_resource() -> Result<()> {
        let path = temp();
        let html = fs::read_to_string(build(&path)?)?;
        let value = gallery_data()?;
        assert_eq!(
            value["templates"].as_array().unwrap().len(),
            crate::templates()?.as_object().unwrap().len()
        );
        assert!(
            value["templates"]
                .as_array()
                .unwrap()
                .iter()
                .all(|t| t["thumb"] == true)
        );
        let cat = crate::load("infographics/catalog.json")?;
        assert_eq!(
            value["igs"].as_array().unwrap().len(),
            cat.as_object()
                .unwrap()
                .values()
                .filter(|v| v.get("qa").and_then(Value::as_str).unwrap_or("ok") == "ok")
                .count()
        );
        assert_eq!(
            value["synopses"].as_array().unwrap().len(),
            crate::synopses()?.as_object().unwrap().len()
        );
        assert!(html.contains("data/infographics/meta-slide-ig.js"));
        assert!(html.contains("viewSynopses"));
        assert!(
            !html
                .split("const D = ")
                .nth(1)
                .unwrap()
                .split(";\nconst TABS")
                .next()
                .unwrap()
                .contains("</script><")
        );
        assert!(html.contains("meta-slide new 덱폴더"));
        fs::write(path.join("index.html"), b"old cached gallery")?;
        assert_eq!(fs::read_to_string(build(&path)?)?, html);
        fs::remove_dir_all(path)?;
        Ok(())
    }
    #[test]
    fn routes_use_data_and_gallery_roots() {
        let root = temp();
        fs::create_dir(root.join("gallery")).unwrap();
        fs::write(root.join("gallery/index.html"), b"gallery").unwrap();
        assert_eq!(route(&root, "/").body, b"gallery");
        let data = crate::data();
        let name = "thumbs/broadside.jpg";
        assert_eq!(
            route(&root, &format!("/data/{name}")).body,
            fs::read(data.join(name)).unwrap()
        );
        assert_eq!(route(&root, "/preview/없는-id/deck.html").status, 404);
        assert_eq!(route(&root, "/data/../slide.py").status, 404);
        assert_eq!(route(&root, "/data/%2e%2e%5Cprivate").status, 403);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn preview_generates_once_and_reuses_cached_deck() -> Result<()> {
        let root = temp();
        let response = route(&root, "/preview/broadside/deck.html");
        assert_eq!(response.status, 200);
        assert!(String::from_utf8_lossy(&response.body).contains("meta-slide.css"));
        let deck = root.join("preview/broadside/deck.html");
        assert!(deck.with_file_name("meta-slide.css").is_file());
        fs::write(&deck, b"existing cached preview")?;
        assert_eq!(
            route(&root, "/preview/broadside/deck.html").body,
            b"existing cached preview"
        );
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn cache_links_cannot_read_or_write_outside_gallery() {
        let root = temp();
        let external = temp();
        fs::write(external.join("index.html"), b"private").unwrap();
        std::os::unix::fs::symlink(&external, root.join("gallery")).unwrap();
        assert_eq!(route(&root, "/").status, 403);
        assert!(ensure_cache_path(&root, &root.join("gallery")).is_err());
        fs::remove_file(root.join("gallery")).unwrap();
        fs::create_dir(root.join("gallery")).unwrap();
        std::os::unix::fs::symlink(external.join("index.html"), root.join("gallery/index.html"))
            .unwrap();
        assert!(
            run(&[
                "--out".into(),
                root.to_string_lossy().into_owned(),
                "--port".into(),
                "0".into(),
                "--no-open".into()
            ])
            .is_err()
        );
        assert_eq!(fs::read(external.join("index.html")).unwrap(), b"private");
        fs::create_dir(root.join("preview")).unwrap();
        std::os::unix::fs::symlink(&external, root.join("preview/broadside")).unwrap();
        assert!(preview("broadside", &root).is_err());
        assert!(!external.join("deck.html").exists());
        let partial = root.join("preview/blue-professional");
        fs::create_dir(&partial).unwrap();
        std::os::unix::fs::symlink(external.join("index.html"), partial.join("meta-slide.css"))
            .unwrap();
        assert!(preview("blue-professional", &root).is_err());
        assert_eq!(fs::read(external.join("index.html")).unwrap(), b"private");
        fs::remove_dir_all(root).unwrap();
        fs::remove_dir_all(external).unwrap();
    }

    #[test]
    #[ignore = "Python baseline differential, run explicitly during migration"]
    fn gallery_html_matches_python_baseline() -> Result<()> {
        let root = temp();
        for name in ["serve", "slide", "localnet"] {
            let result = Command::new("git")
                .args([
                    "show",
                    &format!(
                        "9e2bb2ab95d565bc9276556645eded30fba8411d:skills/meta-slide/{name}.py"
                    ),
                ])
                .output()?;
            anyhow::ensure!(
                result.status.success(),
                "기준 Python 파일을 꺼내지 못했습니다"
            );
            fs::write(root.join(format!("{name}.py")), result.stdout)?;
        }
        let script = r#"
import os, sys
sys.path.insert(0, sys.argv[1])
import serve, slide
data = sys.argv[2]
slide.DATA = data
slide.TEMPLATE_DIRS = (os.path.join(data, 'house'), os.path.join(data, 'templates'))
for name, path in [('INDEX_PATH', 'index.json'), ('FONTS_PATH', 'fonts.json'), ('COLORS_PATH', 'colors.json'), ('MIXES_PATH', 'color_mixes.json'), ('IG_DIR', 'infographics'), ('DIAGRAM_DIR', 'diagrams'), ('SYNOPSIS_DIR', 'synopses')]:
    setattr(slide, name, os.path.join(data, path))
# Gallery asset URLs use slash separators while backslashes stay blocked at the HTTP boundary.
if os.name == 'nt':
    original_relpath = os.path.relpath
    os.path.relpath = lambda *args: original_relpath(*args).replace(chr(92), '/')
serve.build(sys.argv[3])
"#;
        let python = if cfg!(windows) { "python" } else { "python3" };
        let result = Command::new(python)
            .args(["-c", script])
            .arg(&root)
            .arg(crate::data())
            .arg(root.join("old"))
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .output()?;
        anyhow::ensure!(
            result.status.success(),
            "Python 기준 생성 실패: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        let old = fs::read_to_string(root.join("old/index.html"))?
            .replace("python3 slide.py", "meta-slide");
        let new = fs::read_to_string(build(&root.join("new"))?)?;
        if old != new {
            let first = old
                .bytes()
                .zip(new.bytes())
                .position(|(a, b)| a != b)
                .unwrap_or(old.len().min(new.len()));
            return Err(anyhow!(
                "갤러리 HTML 차이 위치 {first}, 기존 {} bytes, Rust {} bytes. 비교 폴더 {}",
                old.len(),
                new.len(),
                root.display()
            ));
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
