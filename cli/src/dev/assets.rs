use super::*;
fn arg<'a>(args: &'a [String], usage: &str) -> Result<&'a str> {
    args.first().map(String::as_str).context(usage.to_owned())
}
pub(super) fn colors(args: &[String]) -> Result<()> {
    let path = arg(args, "사용: meta-slide dev build_colors <colors.csv>")?;
    let mut csv = csv::Reader::from_path(path)?;
    let head = csv.headers()?.clone();
    let roles = [
        ("Primary", "primary"),
        ("On Primary", "on_primary"),
        ("Secondary", "secondary"),
        ("On Secondary", "on_secondary"),
        ("Accent", "accent"),
        ("On Accent", "on_accent"),
        ("Background", "bg"),
        ("Foreground", "fg"),
        ("Card", "card"),
        ("Card Foreground", "card_fg"),
        ("Muted", "muted"),
        ("Muted Foreground", "muted_fg"),
        ("Border", "border"),
    ];
    let mut systems = json!({});
    let slug_re = regex::Regex::new("[^a-z0-9]+")?;
    let color_re = regex::Regex::new("^#[0-9A-Fa-f]{6}$")?;
    let notes_re = regex::Regex::new(r"\s*\[.*?\]\s*")?;
    for row in csv.records() {
        let row = row?;
        let get = |key: &str| {
            head.iter()
                .position(|h| h == key)
                .and_then(|i| row.get(i))
                .unwrap_or("")
        };
        let name = get("Product Type").trim();
        let id = slug_re
            .replace_all(&name.to_lowercase(), "-")
            .trim_matches('-')
            .to_owned();
        let mut rs = serde_json::Map::new();
        for (src, dst) in roles {
            let v = get(src).trim();
            if color_re.is_match(v) {
                rs.insert(dst.into(), json!(v.to_uppercase()));
            }
        }
        if !rs.contains_key("border") && get("Border").trim().starts_with("rgba(") {
            rs.insert("border".into(), json!(get("Border").trim()));
        }
        if rs.len() < roles.len() {
            continue;
        }
        let bg = rs["bg"].as_str().unwrap();
        let lum = crate::deck::rel_lum(bg);
        let mut r = json!({"name":name,"scheme":if lum<0.2{"dark"}else{"light"}});
        r.as_object_mut().unwrap().extend(rs);
        r["notes"] = json!(notes_re.replace_all(get("Notes"), " ").trim());
        systems[&id] = r;
    }
    let count = systems.as_object().unwrap().len();
    let dark = systems
        .as_object()
        .unwrap()
        .values()
        .filter(|v| v["scheme"] == "dark")
        .count();
    let dst = crate::data().join("colors.json");
    write(
        &dst,
        &pretty(
            &json!({"_source":"ui-ux-pro-max-skill colors.csv (MIT) — data/LICENSE-ui-ux-pro-max-colors","systems":systems}),
        ),
    )?;
    println!("색 체계 {count}종 (dark {dark}) → {}", dst.display());
    Ok(())
}
pub(super) fn diagrams(args: &[String]) -> Result<()> {
    let src = PathBuf::from(arg(
        args,
        "사용: meta-slide dev build_diagrams <diagram-design 저장소>",
    )?)
    .canonicalize()?;
    let skill = src.join("skills/diagram-design");
    if !skill.join("references").is_dir() {
        bail!("diagram-design 저장소 루트가 아닙니다: {}", src.display())
    }
    let commit = meta_common::process::command("git")
        .and_then(|mut git| {
            git.arg("--no-pager")
                .arg("--git-dir")
                .arg(src.join(".git"))
                .arg("--work-tree")
                .arg(&src)
                .args([
                    "-c",
                    "core.fsmonitor=false",
                    "-c",
                    "core.hooksPath=",
                    "rev-parse",
                    "--verify",
                    "HEAD",
                ])
                .output()
        })
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or("미확인".into());
    let skill_text = crate::read(&skill.join("SKILL.md"))?;
    let version = regex::Regex::new(r#"version:\s*"([^"]+)""#)?
        .captures(&skill_text)
        .map(|c| c[1].to_owned())
        .unwrap_or("미확인".into());
    let out = crate::data().join("diagrams");
    for folder in ["types", "examples"] {
        let path = out.join(folder);
        if path.exists() {
            fs::remove_dir_all(&path)?;
        }
        fs::create_dir_all(path)?;
    }
    fs::create_dir_all(out.join("verify"))?;
    let defs: Value = serde_json::from_str(constants::DIAGRAMS)?;
    let mut cat = json!({});
    let mut docs = BTreeSet::new();
    let mut count = 0;
    let usage_re = regex::Regex::new(r"python3 scripts/(verify-[a-z]+)\.py")?;
    let aspect_re = regex::Regex::new(r#"<svg[^>]*viewBox="-?[\d.]+ -?[\d.]+ ([\d.]+) ([\d.]+)""#)?;
    for (key, v) in defs.as_object().unwrap() {
        let doc = v[1].as_str().unwrap();
        docs.insert(doc);
        let ex = v[4].as_str().unwrap();
        fs::copy(
            skill.join("references").join(doc),
            out.join("types").join(doc),
        )?;
        let html = crate::read(&skill.join("assets").join(ex))?;
        fs::copy(skill.join("assets").join(ex), out.join("examples").join(ex))?;
        let ver = v[5]
            .as_str()
            .map(|s| s.trim_end_matches(".py").to_owned() + ".txt");
        if let Some(original) = v[5].as_str() {
            count += 1;
            let code = crate::read(&src.join("scripts").join(original))?;
            let desc = code
                .split("\"\"\"")
                .nth(1)
                .context("검증기 설명을 찾지 못했습니다")?;
            write(
                &out.join("verify").join(ver.as_ref().unwrap()),
                &usage_re.replace_all(desc, "meta-slide dev $1"),
            )?;
        }
        let aspect = aspect_re.captures(&html).and_then(|c| {
            Some(crate::round(
                c[1].parse::<f64>().ok()? / c[2].parse::<f64>().ok()?,
                2,
            ))
        });
        cat[key] = json!({"family":key,"desc":v[0],"doc":v[1],"start":v[2],"stop":v[3],"example":v[4],"verify":ver,"limit":v[6],"aspect":aspect});
    }
    fs::copy(src.join("LICENSE"), out.join("LICENSE"))?;
    write(&out.join("catalog.json"), &(pretty(&cat) + "\n"))?;
    write(
        &out.join("SOURCE.md"),
        &format!(
            "# 출처\n\n- https://github.com/cathrynlavery/diagram-design · 커밋 `{commit}` · 스킬 판 {version} · MIT(`LICENSE`)\n- `types/` 유형 문서 · `examples/` 대표 예시(밝은 판)는 원문 그대로입니다. 수치 검증은 `meta-slide dev verify-waterfall`, `verify-slopegraph`, `verify-treemap`으로 실행합니다.\n- 원본의 브랜드 설정·온보딩·프로필 절차는 가져오지 않았습니다. 덱 색·서체가 우선입니다.\n- 다시 만들기 `meta-slide dev build_diagrams <diagram-design 저장소>`\n"
        ),
    )?;
    println!(
        "data/diagrams/: 계열 {} · 문서 {} · 예시 {} · 검증 {count} · 커밋 {}",
        cat.as_object().unwrap().len(),
        docs.len(),
        cat.as_object().unwrap().len(),
        commit.chars().take(7).collect::<String>()
    );
    Ok(())
}
fn family(name: &str) -> Result<(String, String)> {
    let fams: Value = serde_json::from_str(constants::FAMILY)?;
    for pair in fams.as_array().unwrap() {
        let k = pair[0].as_str().unwrap();
        if name.starts_with(k) {
            return Ok((k.into(), pair[1].as_str().unwrap().into()));
        }
    }
    Ok((
        name.split('-').next().unwrap_or(name).into(),
        "인포그래픽".into(),
    ))
}
fn field(name: &str) -> Result<String> {
    let fields: Value = serde_json::from_str(constants::FIELD)?;
    for pair in fields.as_array().unwrap() {
        if name.starts_with(pair[0].as_str().unwrap()) {
            return Ok(pair[1].as_str().unwrap().into());
        }
    }
    Ok("items".into())
}
fn build_catalog() -> Result<()> {
    let out = crate::data().join("infographics");
    let probe = out.join("_probe.html");
    write(
        &probe,
        "<!doctype html><meta charset=\"utf-8\"><script src=\"infographic.min.js\"></script>",
    )?;
    let result = (|| {
        let mut browser = crate::shots::cdp::Browser::launch(1280, 720)?;
        browser.navigate(&probe)?;
        let names=browser.evaluate("() => { const t = AntVInfographic.getTemplates(); return Array.isArray(t) ? t : Object.keys(t); }")?;
        let names: BTreeSet<_> = names
            .as_array()
            .context("인포그래픽 목록이 배열이 아닙니다")?
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let mut cat = json!({});
        for name in names {
            let (fam, desc) = family(name)?;
            let shape = name[fam.len()..].trim_matches('-').replace('-', " ");
            cat[name] = json!({"family":fam,"field":field(name)?,"desc":desc+&if shape.is_empty(){String::new()}else{format!(" · 모양: {shape}")}});
        }
        write(&out.join("catalog.json"), &pretty(&cat))?;
        println!(
            "인포그래픽 템플릿 {}개 → catalog.json",
            cat.as_object().unwrap().len()
        );
        Ok(())
    })();
    let _ = fs::remove_file(probe);
    result
}
pub(super) fn infographics(args: &[String]) -> Result<()> {
    if args.first().map(String::as_str) == Some("--catalog") {
        return build_catalog();
    }
    if args.len() != 2 {
        println!(
            "사용: meta-slide dev build_infographics <antv 패키지 폴더> <tabler 패키지 폴더> | --catalog"
        );
        return Ok(());
    }
    let antv = Path::new(&args[0]);
    let tabler = Path::new(&args[1]);
    let out = crate::data().join("infographics");
    fs::create_dir_all(&out)?;
    fs::copy(
        antv.join("dist/infographic.min.js"),
        out.join("infographic.min.js"),
    )?;
    let av = read_json(&antv.join("package.json"))?["version"]
        .as_str()
        .context("AntV version")?
        .to_owned();
    let tv = read_json(&tabler.join("package.json"))?["version"]
        .as_str()
        .context("Tabler version")?
        .to_owned();
    if antv.join("LICENSE").exists() {
        fs::copy(antv.join("LICENSE"), out.join("LICENSE-antv-infographic"))?;
    }
    fs::copy(tabler.join("LICENSE"), out.join("LICENSE-tabler-icons"))?;
    let meta = read_json(&tabler.join("icons.json"))?;
    let nodes = read_json(&tabler.join("tabler-nodes-outline.json"))?;
    let mut icons = json!({});
    for (name, ns) in nodes.as_object().context("Tabler nodes")? {
        let mut body = String::new();
        for node in ns.as_array().context("Tabler node list")? {
            let tag = node[0].as_str().context("Tabler tag")?;
            let attrs = node[1]
                .as_object()
                .context("Tabler attrs")?
                .iter()
                .filter(|(k, _)| *k != "key")
                .map(|(k, v)| {
                    format!(
                        "{k}=\"{}\"",
                        v.as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| v.to_string())
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            body += &format!("<{tag} {attrs}/>");
        }
        let tags = meta[name]["tags"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .take(12)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        icons[name] = json!([body, tags]);
    }
    write(
        &out.join("icons.js"),
        &format!(
            "/* Tabler Icons {tv} (MIT, https://tabler.io/icons) — outline 아이콘 이름·태그·경로. meta-slide 가 로컬 아이콘 검색에 쓴다. */\nwindow.MS_ICONS={};\n",
            serde_json::to_string(&icons)?
        ),
    )?;
    write(
        &out.join("versions.json"),
        &pretty(
            &json!({"antv_infographic":av,"tabler_icons":tv,"icons":icons.as_object().unwrap().len()}),
        ),
    )?;
    println!(
        "AntV {av} · Tabler {tv} 아이콘 {}개 → {}",
        icons.as_object().unwrap().len(),
        out.display()
    );
    build_catalog()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn family_order_and_fields() {
        assert_eq!(
            family("sequence-interaction-a").unwrap().0,
            "sequence-interaction"
        );
        assert_eq!(
            field("sequence-interaction-a").unwrap(),
            "sequences+relations"
        );
        assert_eq!(field("hierarchy-structure-a").unwrap(), "items");
    }
}
