use super::{data, deck, dump, load, opt, positional, read};
use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn sorted(path: &Path) -> Result<Vec<PathBuf>> {
    if !path.is_dir() {
        return Ok(vec![]);
    }
    let mut paths = fs::read_dir(path)?
        .map(|e| e.map(|e| e.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    paths.sort();
    Ok(paths)
}
pub fn templates() -> Result<Value> {
    let idx = if data().join("index.json").exists() {
        load("index.json")?
    } else {
        json!({})
    };
    let mut out = Map::new();
    for base in ["house", "templates"] {
        for p in sorted(&data().join(base))? {
            let path = p.join("template.json");
            if !path.exists() {
                continue;
            }
            let slug = p.file_name().unwrap().to_string_lossy().into_owned();
            let mut t: Value = match serde_json::from_str(&read(&path)?) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("meta-slide: {slug}/template.json 을 읽지 못해 건너뜀 ({e})");
                    continue;
                }
            };
            t["slug"] = json!(slug);
            t["dir"] = json!(p);
            t["house"] = json!(base == "house");
            if let Some(extra) = idx[&slug].as_object() {
                for (k, v) in extra {
                    if t.get(k).is_none() || matches!(k.as_str(), "layouts" | "accents") {
                        t[k] = v.clone()
                    }
                }
            }
            out.insert(slug, t);
        }
    }
    Ok(Value::Object(out))
}
pub fn synopses() -> Result<Value> {
    let mut out = Map::new();
    for p in sorted(&data().join("synopses"))? {
        if p.extension().is_none_or(|x| x != "json") {
            continue;
        }
        match serde_json::from_str::<Value>(&read(&p)?) {
            Ok(s) => {
                out.insert(s["slug"].as_str().context("slug 누락")?.to_owned(), s);
            }
            Err(e) => eprintln!(
                "meta-slide: synopses/{} 를 읽지 못해 건너뜀 ({e})",
                p.file_name().unwrap().to_string_lossy()
            ),
        }
    }
    Ok(Value::Object(out))
}
pub fn fonts() -> Result<Value> {
    Ok(load("fonts.json")?["fonts"].take())
}
pub fn layouts() -> Value {
    load("layouts.json").expect("레이아웃 자료가 필요합니다")
}
pub fn ig_families(cat: &Value, usable: bool, min: Option<f64>) -> Value {
    let mut fam = Map::new();
    for (name, v) in cat.as_object().unwrap() {
        if usable && v.get("qa").is_some_and(|x| x != "ok")
            || min.is_some_and(|m| v["aspect"].as_f64().unwrap_or(0.) < m)
        {
            continue;
        }
        let k = text(&v["family"]);
        let f = fam
            .entry(k)
            .or_insert_with(|| json!({"desc":text(&v["desc"]).split(" · 모양").next(),"names":[]}));
        f["names"].as_array_mut().unwrap().push(json!(name));
    }
    Value::Object(fam)
}
pub fn ig_example(name: &str, cat: &Value) -> Result<String> {
    let examples = load("infographics/examples.json")?;
    let key = if name == "compare-swot" {
        "compares:swot"
    } else if name.contains("quadrant") {
        "compares:quadrant"
    } else {
        text(&cat[name]["field"])
    };
    Ok(text(examples.get(key).unwrap_or(&examples["lists"])).replace("{name}", name))
}
fn history_path() -> Result<PathBuf> {
    if let Some(p) = env::var_os("META_SLIDE_HISTORY") {
        return Ok(p.into());
    }
    Ok(env::home_dir()
        .context("홈 폴더를 찾을 수 없습니다")?
        .join(".local/share/meta-slide/history.jsonl"))
}
pub fn history() -> Result<Vec<Value>> {
    let path = history_path()?;
    if !path.exists() {
        return Ok(vec![]);
    }
    Ok(read(&path)?
        .lines()
        .filter_map(|s| serde_json::from_str(s).ok())
        .collect())
}
fn record(dir: &str, args: &[String]) -> Result<()> {
    let path = history_path()?;
    let m: Value = serde_json::from_str(&read(&Path::new(dir).join("meta-slide.json"))?)?;
    let row = json!({"at":chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%z").to_string(),"deck":crate::absolute(Path::new(dir))?,"series":opt(args,"--series"),"title":opt(args,"--title").unwrap_or(""),"synopsis":opt(args,"--synopsis").filter(|x|!x.is_empty()).or(m["synopsis"].as_str()),"template":m["template"],"color":m["color"],"title_font":m["title_font"],"body_font":m["body_font"]});
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?
    }
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    writeln!(f, "{}", dump(&row, false))?;
    println!("이력 기록: {}", path.display());
    Ok(())
}
fn diagram_doc(d: &Value) -> Result<String> {
    let content = read(&data().join("diagrams/types").join(text(&d["doc"])))?;
    let mut doc = content.as_str();
    if let Some(start) = d["start"].as_str() {
        doc = &doc[doc.find(start).context("도식 문서에 시작 제목 누락")?..]
    }
    for stop in [d["stop"].as_str(), Some("## Examples")]
        .into_iter()
        .flatten()
    {
        if let Some(i) = doc.match_indices(stop).find(|(i, _)| *i > 0) {
            doc = &doc[..i.0]
        }
    }
    Ok(doc.trim().to_owned())
}
fn contract(d: &Value) -> Result<String> {
    let Some(name) = d["verify"].as_str() else {
        return Ok(String::new());
    };
    Ok(read(
        &data()
            .join("diagrams/verify")
            .join(name)
            .with_extension("txt"),
    )?
    .trim()
    .to_owned())
}
fn diagram(key: Option<&str>) -> Result<()> {
    let cat = load("diagrams/catalog.json")?;
    let Some(k) = key else {
        for (k, d) in cat.as_object().unwrap() {
            println!(
                "{k:12} {} · {}{}",
                text(&d["desc"]),
                text(&d["limit"]),
                if d["verify"].is_string() {
                    " · 수치 검증"
                } else {
                    ""
                }
            );
        }
        println!(
            "\n{}계열 — AntV 에 없는 것만 · 배치 문법 diagram-design (MIT, data/diagrams/SOURCE.md) · meta-slide diagram <계열>",
            cat.as_object().unwrap().len()
        );
        return Ok(());
    };
    let Some(d) = cat.get(k) else {
        bail!("모르는 계열: {k} — meta-slide diagram 으로 목록")
    };
    println!(
        "# {k} — {} · 장 하나에 {}(넘으면 장을 나눈다)",
        text(&d["desc"]),
        text(&d["limit"])
    );
    println!("{}", read(&data().join("diagrams/rules.txt"))?.trim_end());
    println!(
        "\n[그릇] <div class=\"ms-ig\" data-ms-diagram=\"{k}\" style=\"width:100%; height:620px; margin-top:28px\"><svg viewBox=\"0 0 1680 620\" width=\"100%\" height=\"100%\" role=\"img\">…</svg></div>"
    );
    println!(
        "\n[배치 문법 — data/diagrams/types/{}] (영문 원문 · px 값은 문서 크기라 위 규약의 글자 크기로 키운다)\n",
        text(&d["doc"])
    );
    println!("{}", diagram_doc(d)?);
    let c = contract(d)?;
    if !c.is_empty() {
        println!(
            "\n[수치 선언 — shots 가 verify/{} 로 대조]\n\n{c}",
            text(&d["verify"])
        )
    }
    println!(
        "\n[원본 예시] data/diagrams/examples/{} (참고용 — 붙여 넣지 않는다)",
        text(&d["example"])
    );
    Ok(())
}
fn ig(arg: Option<&str>) -> Result<()> {
    let cat = load("infographics/catalog.json")?;
    let Some(a) = arg else {
        let families = ig_families(&cat, true, Some(1.3));
        let mut list: Vec<_> = families.as_object().unwrap().iter().collect();
        list.sort_by_key(|(_, v)| std::cmp::Reverse(v["names"].as_array().unwrap().len()));
        for (k, v) in list {
            println!(
                "{k:30} {:>3}종  {}",
                v["names"].as_array().unwrap().len(),
                text(&v["desc"])
            )
        }
        let items = cat.as_object().unwrap();
        let bad = items
            .values()
            .filter(|v| v.get("qa").is_some_and(|q| q != "ok"))
            .count();
        println!(
            "\n쓸 수 있는 {}종 / 전체 {}종(영문 고정 문구 등 {bad}종 제외) · AntV Infographic (MIT) · meta-slide ig <계열|템플릿>",
            items.len() - bad,
            items.len()
        );
        return Ok(());
    };
    if let Some(v) = cat.get(a) {
        let warn = if v["qa"] == "fixed_latin" {
            format!(
                " · ⚠ 영문 고정 문구 {}",
                dump(&v["fixed_latin"], false).replace('"', "'")
            )
        } else {
            String::new()
        };
        println!(
            "# {a} — {} · 데이터 필드 {}{warn}",
            text(&v["desc"]),
            text(&v["field"])
        );
        println!(
            "# 흐름형 장(헤드라인 아래로 요소가 쌓이는 템플릿)은 아래처럼 블록으로, 절대 위치 장(deck-stage 1920x1080 좌표)은 style 을 position:absolute; left/top/width/height 로 바꾼다. 헤드라인과 겹치지 않게 shots 로 확인"
        );
        println!(
            "<div class=\"ms-ig\" style=\"width:100%; height:600px; margin-top:28px\">\n<script type=\"text/x-infographic\">\n{}\n</script></div>",
            ig_example(a, &cat)?
        );
    } else if let Some(names) = ig_families(&cat, false, None)[a]["names"].as_array() {
        for n in names {
            let name = text(n);
            let v = &cat[name];
            let flag = v["qa"]
                .as_str()
                .filter(|q| *q != "ok")
                .map(|q| format!("  ⚠ {q}"))
                .unwrap_or_default();
            println!("{name:60} {}{flag}", text(&v["desc"]));
        }
    } else {
        bail!("모르는 계열·템플릿: {a}")
    }
    Ok(())
}
fn colors(args: &[String]) -> Result<()> {
    let scheme = opt(args, "--scheme");
    let mood = opt(args, "--mood");
    let moods = ["blue", "ink", "deep", "black", "soft", "vivid", "mid"];
    if let Some(m) = mood
        && !moods.contains(&m)
    {
        bail!("없는 분위기: {m} ({})", moods.join(" · "))
    }
    let colors = deck::colors()?;
    let items = colors.as_object().unwrap();
    if mood.is_none() {
        eprintln!(
            "색 조합 {}종은 --mood {} 로 본다",
            items.values().filter(|v| v["mood"].is_string()).count(),
            moods.join("|")
        )
    }
    for (k, c) in items {
        if scheme.is_some_and(|s| s != c["scheme"]) || mood != c["mood"].as_str() {
            continue;
        }
        let bg = text(&c["bg"]);
        let fg = text(&c["fg"]);
        println!(
            "{k:34} {:5} 주 {} 강조 {} 바탕 {bg} 글자 {fg} 대비 {:.1}",
            text(&c["scheme"]),
            text(&c["primary"]),
            text(&c["accent"]),
            deck::contrast(fg, bg)
        );
    }
    Ok(())
}
pub fn run(cmd: &str, args: &[String]) -> Result<()> {
    let arg = positional(args).first().copied();
    match cmd {
        "templates" => {
            let mut ts = templates()?;
            let items = ts.as_object_mut().unwrap();
            if args.iter().any(|a| a == "--json") {
                for t in items.values_mut() {
                    t.as_object_mut().unwrap().shift_remove("dir");
                }
                println!("{}", dump(&ts, true));
            } else {
                for (k, t) in items.iter() {
                    let tag = if t["house"] == true { "사내" } else { "MIT" };
                    let label = t["tagline_ko"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .unwrap_or(text(&t["tagline"]));
                    println!("{k:20} {:5} {tag:3} {label}", text(&t["scheme"]));
                }
                println!(
                    "\n{}종 · house={} · 레이아웃 색인 {}",
                    items.len(),
                    items.values().filter(|t| t["house"] == true).count(),
                    if data().join("index.json").exists() {
                        "있음"
                    } else {
                        "없음(meta-slide dev build_index)"
                    }
                );
            }
        }
        "layouts" => {
            let ts = templates()?;
            let t = ts
                .get(arg.unwrap_or(""))
                .context("사용: layouts <템플릿>")?;
            if let Some(ls) = t["layouts"].as_array() {
                for x in ls {
                    println!(
                        "{:>2}. {:10} 「{}」 {}",
                        x["i"].as_u64().unwrap() + 1,
                        text(&x["layout"]),
                        text(&x["label"]),
                        text(&x["text"]).chars().take(70).collect::<String>()
                    )
                }
            }
        }
        "fonts" => {
            for (k, f) in fonts()?.as_object().unwrap() {
                println!(
                    "{k:22} {:5} {:7} {} — {}",
                    text(&f["role"]),
                    text(&f["kind"]),
                    text(&f["name"]),
                    text(&f["desc"]).chars().take(60).collect::<String>()
                )
            }
        }
        "colors" => colors(args)?,
        "ig" => ig(arg)?,
        "diagram" => diagram(arg)?,
        "record" => record(
            arg.context("사용: record <덱폴더> [--series 이름] [--title 제목]")?,
            args,
        )?,
        "history" => {
            for h in history()? {
                let series = h["series"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("-");
                println!(
                    "{}  {series:14} {:24} {:20} {}/{}  {}",
                    text(&h["at"]).chars().take(16).collect::<String>(),
                    text(&h["synopsis"]),
                    text(&h["template"]),
                    text(&h["title_font"]),
                    text(&h["body_font"]),
                    text(&h["title"])
                );
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}
#[cfg(test)]
mod tests;
