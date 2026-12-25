use anyhow::Result;
use serde_json::{Value, json};
#[path = "shots/cdp.rs"]
pub mod cdp;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_repeat_threshold_and_appendix() {
        let flow = json!({"sig":"div.fl>div.nd","img":0,"text":200});
        let mut sigs = vec![
            (3, flow.clone()),
            (5, flow.clone()),
            (7, flow.clone()),
            (9, flow.clone()),
        ];
        sigs.push((4, json!({"sig":"div.fl>div.nd","img":1,"text":200})));
        sigs.push((6, json!({"sig":"div.fl>div.nd","img":0,"text":40})));
        sigs.push((
            10,
            json!({"sig":"div.fl>div.nd","img":0,"text":200,"appendix":1}),
        ));
        assert_eq!(
            layout_repeats(&sigs),
            json!([{"layout":"div.fl>div.nd","slides":[3,5,7,9]}])
        );
        assert_eq!(layout_repeats(&sigs[..3]), json!([]));
    }
    #[test]
    fn table_heavy_excludes_appendix() {
        assert_eq!(
            table_heavy(&[
                (3, json!({"table":1})),
                (5, json!({"table":1})),
                (7, json!({"table":0}))
            ]),
            json!([3, 5])
        );
        assert_eq!(
            table_heavy(&[
                (3, json!({"table":1})),
                (9, json!({"table":1,"appendix":1}))
            ]),
            json!([])
        );
    }
    #[test]
    fn relative_paths_use_python_abspath_normalization() {
        assert_eq!(
            crate::absolute(Path::new("a/../b/./deck.html")).unwrap(),
            std::env::current_dir().unwrap().join("b/deck.html")
        );
    }
    #[test]
    fn institutional_template_has_no_full_width_title_rule() {
        let text =
            crate::read(&crate::data().join("templates/hd-institutional-swiss/template.html"))
                .unwrap();
        let border = regex::Regex::new(r"border-(top|bottom):\s*\d").unwrap();
        for selector in [".top", ".st>div"] {
            let body = text
                .split(&format!("\n{selector}{{"))
                .nth(1)
                .unwrap()
                .split('}')
                .next()
                .unwrap();
            assert!(!border.is_match(body), "{selector}");
        }
    }
    #[test]
    fn original_checks_and_navigation_are_preserved() {
        let check = include_str!("shots/check_js.js");
        for rule in [
            "const deco",
            "msDiagram",
            "title, desc",
            "ig-tight",
            "foreignObject",
            "text-overlap",
            "title-rule",
            "box-overlap",
        ] {
            assert!(check.contains(rule));
        }
        assert!(include_str!("shots/finish_anim_js.js").contains("finish()"));
        for term in ["ig:", "TABLE", "appendix"] {
            assert!(include_str!("shots/layout_sig_js.js").contains(term));
        }
    }
}

use anyhow::Context;
pub use cdp::Browser;
use image::{Rgb, RgbImage, imageops};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};
fn truth(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}
pub fn layout_repeats(sigs: &[(usize, Value)]) -> Value {
    let mut groups: Vec<(String, Vec<usize>)> = vec![];
    for (n, s) in sigs {
        if let Some(sig) = s["sig"].as_str().filter(|s| !s.is_empty())
            && !truth(&s["img"])
            && !truth(&s["appendix"])
            && s["text"].as_u64().unwrap_or(0) >= 120
        {
            if let Some((_, list)) = groups.iter_mut().find(|(k, _)| k == sig) {
                list.push(*n);
            } else {
                groups.push((sig.into(), vec![*n]));
            }
        }
    }
    groups.retain(|(_, v)| v.len() >= 4);
    groups.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    Value::Array(
        groups
            .into_iter()
            .map(|(k, v)| json!({"layout":k,"slides":v}))
            .collect(),
    )
}
pub fn table_heavy(sigs: &[(usize, Value)]) -> Value {
    let ns: Vec<_> = sigs
        .iter()
        .filter(|(_, s)| truth(&s["table"]) && !truth(&s["appendix"]))
        .map(|(n, _)| *n)
        .collect();
    if ns.len() < 2 { json!([]) } else { json!(ns) }
}

pub fn contact_sheet(paths: &[PathBuf], out: &Path) -> Result<Option<PathBuf>> {
    if paths.is_empty() {
        return Ok(None);
    }
    let first = image::open(&paths[0])?;
    let width = 480;
    let h = width * first.height() / first.width();
    let mut sheet = RgbImage::from_pixel(
        4 * width + 5 * 8,
        (paths.len() as u32).div_ceil(4) * (h + 26) + 8,
        Rgb([255, 255, 255]),
    );
    for (i, p) in paths.iter().enumerate() {
        let im = image::open(p)?.into_rgb8();
        let im = resize(&im, width, h);
        let x = 8 + (i as u32 % 4) * (width + 8);
        let y = 8 + (i as u32 / 4) * (h + 26);
        imageops::replace(&mut sheet, &im, x.into(), (y + 18).into());
        draw_number(&mut sheet, x, y + 2, i + 1);
    }
    sheet.save(out)?;
    Ok(Some(out.to_owned()))
}
#[path = "shots/digits.rs"]
mod digits;
fn draw_number(image: &mut RgbImage, x: u32, y: u32, n: usize) {
    for (i, c) in n.to_string().bytes().enumerate() {
        for row in 0..10 {
            for col in 0..6 {
                let alpha = digits::DIGITS[(c - b'0') as usize][row * 6 + col];
                let p = 255 - alpha;
                image.put_pixel(
                    x + i as u32 * 6 + col as u32,
                    y + row as u32,
                    Rgb([p, p, p]),
                );
            }
        }
    }
}

fn finish(b: &mut Browser) -> Result<()> {
    b.evaluate(include_str!("shots/finish_anim_js.js"))?;
    b.evaluate("() => window.metaSlideFit && window.metaSlideFit(document)")?;
    b.evaluate(include_str!("shots/hide_ui_js.js"))?;
    Ok(())
}
pub fn capture(
    deck: &Path,
    out: Option<&Path>,
    pdf: bool,
    wait_ms: u64,
    ko_sample: bool,
) -> Result<Value> {
    let deck = crate::absolute(deck)?;
    let out = crate::absolute(
        &out.map(Path::to_owned)
            .unwrap_or_else(|| deck.parent().unwrap().join("shots")),
    )?;
    fs::create_dir_all(&out)?;
    let old = regex::Regex::new(r"^slide-\d+\.png$")?;
    for f in fs::read_dir(&out)? {
        let f = f?;
        if old.is_match(&f.file_name().to_string_lossy()) {
            fs::remove_file(f.path())?;
        }
    }
    let fonts = crate::load("fonts.json")?;
    let mut want = BTreeSet::new();
    let meta = deck.parent().unwrap().join("meta-slide.json");
    if meta.exists() {
        let m: Value = serde_json::from_str(&crate::read(&meta)?)?;
        for role in ["title_font", "body_font"] {
            let id = m[role].as_str().context("덱 서체 식별자가 없습니다")?;
            let family = fonts["fonts"][id]["family"]
                .as_str()
                .context("덱에 지정한 서체가 없습니다")?;
            want.insert(family.to_owned());
        }
    }
    let mut report = json!({"deck":deck,"slides":[],"shots":[],"fonts_expected":want});
    let mut b = Browser::launch(1920, 1080)?;
    b.navigate(&deck)?;
    thread::sleep(Duration::from_millis(600));
    if ko_sample {
        b.evaluate(include_str!("shots/ko_sample_js.js"))?;
        b.evaluate("document.fonts.ready.then(() => true)")?;
        thread::sleep(Duration::from_millis(500));
    }
    let n = b
        .evaluate(include_str!("shots/slide_count_js.js"))?
        .as_u64()
        .context("장 수를 읽을 수 없습니다")?;
    b.call("DOM.enable", json!({}))?;
    b.call("CSS.enable", json!({}))?;
    let mut prev: Option<Vec<u8>> = None;
    let mut sigs = vec![];
    let mut paths = vec![];
    let sysfont =
        regex::Regex::new(r"(?i)(Apple ?SD|Gothic Neo|Malgun|Gulim|Batang|Dotum|Arial Unicode)")?;
    for i in 0..n {
        if i > 0 {
            b.arrow_right()?;
            thread::sleep(Duration::from_millis(wait_ms));
        }
        finish(&mut b)?;
        let path = out.join(format!("slide-{:02}.png", i + 1));
        let mut png = b.screenshot_png()?;
        if prev.as_ref() == Some(&png) {
            thread::sleep(Duration::from_millis(1200));
            b.arrow_right()?;
            thread::sleep(Duration::from_millis(wait_ms));
            finish(&mut b)?;
            png = b.screenshot_png()?;
        }
        if prev.as_ref() == Some(&png) {
            report["note"] = json!(format!(
                "{}장에서 화면이 바뀌지 않아 멈춤(내비게이션 확인)",
                i + 1
            ));
            break;
        }
        fs::write(&path, &png)?;
        prev = Some(png);
        paths.push(path.clone());
        report["shots"].as_array_mut().unwrap().push(json!(path));
        let mut chk = b.evaluate(include_str!("shots/check_js.js"))?;
        sigs.push((
            (i + 1) as usize,
            b.evaluate(include_str!("shots/layout_sig_js.js"))?,
        ));
        if let Some(diagrams) = b
            .evaluate(include_str!("shots/diagram_svg_js.js"))?
            .as_array()
        {
            for dg in diagrams {
                let name = dg["name"].as_str().unwrap_or("");
                for msg in crate::dev::verify(name, dg["svg"].as_str().unwrap_or(""))
                    .iter()
                    .take(4)
                {
                    chk["issues"].as_array_mut().context("검사 결과가 잘못됐습니다")?.push(json!({"kind":"diagram-math","text":format!("{name} {}",msg.chars().take(160).collect::<String>())}));
                }
            }
        }
        let mut used = serde_json::Map::new();
        let mut fallback = BTreeSet::new();
        let mut unchecked = 0;
        if chk["ko"].as_array().is_some_and(|a| !a.is_empty()) {
            let doc = b.call("DOM.getDocument", json!({"depth":-1}))?;
            let ids = b.call(
                "DOM.querySelectorAll",
                json!({"nodeId":doc["root"]["nodeId"],"selector":"[data-ms-k]"}),
            )?;
            for nid in ids["nodeIds"]
                .as_array()
                .context("한글 요소 목록이 없습니다")?
            {
                let result = (|| -> Result<(usize, Value)> {
                    let node = b.call("DOM.describeNode", json!({"nodeId":nid}))?;
                    let attrs = node["node"]["attributes"]
                        .as_array()
                        .context("요소 속성이 없습니다")?;
                    let k = attrs
                        .windows(2)
                        .find(|p| p[0] == "data-ms-k")
                        .context("한글 요소 번호가 없습니다")?[1]
                        .as_str()
                        .context("한글 요소 번호가 잘못됐습니다")?
                        .parse()?;
                    let fonts = b.call("CSS.getPlatformFontsForNode", json!({"nodeId":nid}))?;
                    Ok((k, fonts))
                })();
                let (k, fonts_n) = match result {
                    Ok(v) => v,
                    Err(_) => {
                        unchecked += 1;
                        continue;
                    }
                };
                let sym = chk["ko"][k]["sym"].as_u64().unwrap_or(0);
                for f in fonts_n["fonts"]
                    .as_array()
                    .context("서체 결과가 없습니다")?
                {
                    let family = f["familyName"].as_str().context("서체 이름이 없습니다")?;
                    let count = f["glyphCount"].as_u64().unwrap_or(0);
                    let total = used.get(family).and_then(Value::as_u64).unwrap_or(0) + count;
                    used.insert(family.into(), json!(total));
                    if !want.is_empty() && sysfont.is_match(family) && count > sym {
                        fallback.insert(family.to_owned());
                    }
                }
            }
        }
        let fixes = b.evaluate("() => document.querySelectorAll('[data-ms-fix]').length")?;
        let issues: Vec<_> = chk["issues"]
            .as_array()
            .context("검사 문제 목록이 없습니다")?
            .iter()
            .take(8)
            .cloned()
            .collect();
        report["slides"].as_array_mut().unwrap().push(json!({"n":i+1,"issues":issues,"fonts_used":used,"fallback_fonts":fallback,"ms_fixes":fixes,"ko_unchecked":unchecked}));
    }
    if pdf && !paths.is_empty() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let mut html = String::from(
            "<!doctype html><style>@page{size:1280px 720px;margin:0}html,body{margin:0}img{display:block;width:1280px;height:720px;break-after:page}img:last-child{break-after:auto}</style>",
        );
        for path in &paths {
            html.push_str(&format!(
                "<img src=\"data:image/png;base64,{}\">",
                STANDARD.encode(fs::read(path)?)
            ));
        }
        let page = tempfile::Builder::new()
            .prefix("meta-slide-print-")
            .suffix(".html")
            .tempfile()?;
        fs::write(page.path(), html)?;
        b.navigate(page.path())?;
        anyhow::ensure!(
            b.evaluate("[...document.images].every(i=>i.complete&&i.naturalWidth>0)")? == true,
            "PDF용 캡처 이미지를 읽지 못했습니다"
        );
        let pdf=b.call("Page.printToPDF",json!({"printBackground":true,"paperWidth":40.0/3.0,"paperHeight":7.5,"marginTop":0,"marginBottom":0,"marginLeft":0,"marginRight":0,"preferCSSPageSize":true,"displayHeaderFooter":false}))?;
        let path = out.join("deck.pdf");
        fs::write(
            &path,
            STANDARD.decode(pdf["data"].as_str().context("PDF 데이터 누락")?)?,
        )?;
        report["pdf"] = json!(path);
    }
    report["layout_repeats"] = layout_repeats(&sigs);
    report["table_heavy"] = table_heavy(&sigs);
    report["sheet"] = json!(contact_sheet(&paths, &out.join("sheet.png"))?);
    Ok(report)
}
pub fn run(args: &[String]) -> Result<()> {
    let pos = crate::positional(args);
    let deck = pos
        .first()
        .context("사용: shots <덱.html> [--out 폴더] [--pdf]")?;
    let report = capture(
        Path::new(deck),
        crate::opt(args, "--out").map(Path::new),
        args.iter().any(|a| a == "--pdf"),
        700,
        args.iter().any(|a| a == "--ko-sample"),
    )?;
    let dir = report["shots"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(Value::as_str)
        .and_then(|s| Path::new(s).parent())
        .unwrap_or(Path::new("."));
    fs::write(dir.join("report.json"), crate::dump(&report, true))?;
    if args.iter().any(|a| a == "--json") {
        println!("{}", crate::dump(&report, true));
        return Ok(());
    }
    let shots = report["shots"].as_array().unwrap();
    let sheet = report["sheet"].as_str().unwrap_or("None");
    println!(
        "캡처 {}장 · 한 장 모음 {sheet}{}",
        shots.len(),
        report["pdf"]
            .as_str()
            .map(|p| format!(" · PDF {p}"))
            .unwrap_or_default()
    );
    if let Some(note) = report["note"].as_str() {
        println!("주의: {note}");
    }
    let mut bad = 0;
    for s in report["slides"].as_array().unwrap() {
        let mut msgs: Vec<_> = s["issues"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| {
                format!(
                    "{}「{}」",
                    x["kind"].as_str().unwrap_or(""),
                    x["text"].as_str().unwrap_or("")
                )
            })
            .collect();
        let fallback: Vec<_> = s["fallback_fonts"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        if !fallback.is_empty() {
            msgs.push(format!(
                "한글이 대체 서체로 그려짐: {}",
                fallback.join(", ")
            ));
        }
        if s["ko_unchecked"].as_u64().unwrap_or(0) > 0 {
            msgs.push(format!(
                "한글 요소 {}개는 서체를 재지 못함(다시 shots)",
                s["ko_unchecked"]
            ));
        }
        if !msgs.is_empty() {
            bad += 1;
            println!("  {:>2}장: {}", s["n"].as_u64().unwrap(), msgs.join(" · "));
        }
    }
    for rp in report["layout_repeats"].as_array().unwrap() {
        bad += 1;
        println!(
            "  틀 반복 {}장({}): {} — 장마다 내용 구조(퍼짐·주고받음·갈림·비중·순환·계단·비교)에 맞는 ig·diagram 계열로 바꾼다",
            rp["slides"].as_array().unwrap().len(),
            numbers(&rp["slides"]),
            rp["layout"]
                .as_str()
                .unwrap()
                .chars()
                .take(90)
                .collect::<String>()
        );
    }
    if let Some(t) = report["table_heavy"].as_array().filter(|a| !a.is_empty()) {
        bad += 1;
        println!(
            "  표 위주 {}장({}): 표만으로는 한눈에 안 읽힌다 — 겹침은 벤, 단계별 기능은 레인×단계 기능 지도, 두 대상은 좌우 비교, 선택지는 2축 지도로 그리고 상세 표는 부록 장(<section data-ms-appendix>)으로 옮긴다",
            t.len(),
            numbers(&report["table_heavy"])
        );
    }
    println!(
        "자동 검사: {} — 그래도 sheet.png 를 눈으로 본다(강약·도식·자간)",
        if bad == 0 {
            "문제 없음".into()
        } else {
            format!("{bad}건 문제")
        }
    );
    Ok(())
}
fn numbers(v: &Value) -> String {
    v.as_array()
        .unwrap()
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod image_tests {
    use super::*;
    #[test]
    fn contact_resize_matches_pillow_bicubic() {
        let input = RgbImage::from_fn(13, 11, |x, y| {
            Rgb([
                ((x * 37 + y * 11) % 256) as u8,
                ((x * 13 + y * 29) % 256) as u8,
                ((x * 71 + y * 17) % 256) as u8,
            ])
        });
        assert_eq!(
            resize(&input, 4, 3).into_raw(),
            vec![
                62, 57, 108, 174, 100, 131, 88, 152, 121, 154, 181, 119, 106, 166, 129, 167, 185,
                131, 90, 144, 135, 189, 87, 123, 149, 108, 135, 122, 81, 133, 118, 83, 123, 157,
                125, 146
            ]
        );
        assert_eq!(
            resize_lanczos(&input, 4, 3).into_raw(),
            vec![
                56, 50, 106, 179, 98, 133, 86, 158, 122, 151, 186, 118, 108, 171, 127, 170, 190,
                131, 86, 144, 136, 194, 85, 124, 157, 110, 136, 118, 79, 132, 117, 77, 121, 161,
                124, 148
            ]
        );
    }
}

fn bicubic(x: f64) -> f64 {
    let x = x.abs();
    if x < 1.0 {
        ((1.5 * x - 2.5) * x) * x + 1.0
    } else if x < 2.0 {
        ((-0.5 * x + 2.5) * x - 4.0) * x + 2.0
    } else {
        0.0
    }
}
fn coefficients(
    input: u32,
    output: u32,
    support: f64,
    kernel: fn(f64) -> f64,
) -> Vec<(u32, Vec<i32>)> {
    let scale = f64::from(input) / f64::from(output);
    let filter = scale.max(1.0);
    let support = support * filter;
    (0..output)
        .map(|out| {
            let center = (f64::from(out) + 0.5) * scale;
            let low = ((center - support + 0.5) as i64).max(0) as u32;
            let high = ((center + support + 0.5) as i64).min(i64::from(input)) as u32;
            let weights: Vec<_> = (low..high)
                .map(|i| kernel((f64::from(i) - center + 0.5) / filter))
                .collect();
            let total: f64 = weights.iter().sum();
            (
                low,
                weights
                    .into_iter()
                    .map(|v| (v / total * 4194304.0).round() as i32)
                    .collect(),
            )
        })
        .collect()
}
fn resize(input: &RgbImage, w: u32, h: u32) -> RgbImage {
    resize_with(input, w, h, 2.0, bicubic)
}
pub fn resize_lanczos(input: &RgbImage, w: u32, h: u32) -> RgbImage {
    fn lanczos(x: f64) -> f64 {
        let x = x.abs();
        if x == 0.0 {
            1.0
        } else if x >= 3.0 {
            0.0
        } else {
            let p = std::f64::consts::PI * x;
            p.sin() * (p / 3.0).sin() / (p * p / 3.0)
        }
    }
    resize_with(input, w, h, 3.0, lanczos)
}
fn resize_with(input: &RgbImage, w: u32, h: u32, support: f64, kernel: fn(f64) -> f64) -> RgbImage {
    let horizontal = coefficients(input.width(), w, support, kernel);
    let vertical = coefficients(input.height(), h, support, kernel);
    let temp = RgbImage::from_fn(w, input.height(), |x, y| {
        let (start, weights) = &horizontal[x as usize];
        let mut sum = [2097152i64; 3];
        for (i, weight) in weights.iter().enumerate() {
            let p = input.get_pixel(*start + i as u32, y);
            for ch in 0..3 {
                sum[ch] += i64::from(p[ch]) * i64::from(*weight);
            }
        }
        Rgb(sum.map(|v| (v >> 22).clamp(0, 255) as u8))
    });
    RgbImage::from_fn(w, h, |x, y| {
        let (start, weights) = &vertical[y as usize];
        let mut sum = [2097152i64; 3];
        for (i, weight) in weights.iter().enumerate() {
            let p = temp.get_pixel(x, *start + i as u32);
            for ch in 0..3 {
                sum[ch] += i64::from(p[ch]) * i64::from(*weight);
            }
        }
        Rgb(sum.map(|v| (v >> 22).clamp(0, 255) as u8))
    })
}
