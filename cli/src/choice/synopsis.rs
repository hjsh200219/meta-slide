use super::*;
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
];

pub fn script_excerpt(text: &str, n: usize) -> String {
    if text.chars().count() <= n {
        return text.to_owned();
    }
    let head = n * 3 / 4;
    let tail = text
        .chars()
        .rev()
        .take(n - head)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<String>();
    format!("{}\n…(중략)…\n{}", cut(text, head), tail)
}
pub(super) fn synopsis_desc(s: &Value) -> String {
    let ins = if truth(&s["inspired_by"]) {
        format!(" | 본보기: {}", strv(&s["inspired_by"]))
    } else {
        String::new()
    };
    cut(
        &format!(
            "{}: {} | 어울림: {} | 원고 신호: {} | 청중: {} | 피할 곳: {}{ins}",
            strv(&s["name_ko"]),
            strv(&s["tagline_ko"]),
            strv(&s["best_for_ko"]),
            strv(&s["signals_ko"]),
            strv(&s["audience_ko"]),
            strv(&s["avoid_for_ko"])
        ),
        700,
    )
}
pub fn pick_synopsis(
    text: &str,
    id: Option<&str>,
    use_jev: bool,
    series: Option<&str>,
    history: Option<&str>,
    n: usize,
) -> Result<Value> {
    pick_synopsis_with(
        text,
        id,
        use_jev.then_some(&RealJev as &dyn Jev),
        series,
        history,
        n,
    )
}
pub(super) fn pick_synopsis_with(
    text: &str,
    id: Option<&str>,
    jev: Option<&dyn Jev>,
    series: Option<&str>,
    history: Option<&str>,
    n: usize,
) -> Result<Value> {
    let syns = crate::synopses()?;
    if object(&syns).is_empty() {
        bail!(
            "시놉시스 전략이 없습니다: {}",
            crate::data().join("synopses").display()
        );
    }
    let fm = parse_front_matter(text).0;
    let rows = history_at(history)?;
    let hit = series_hit(series, &rows);
    let mut r =
        json!({"synopsis":null,"how":null,"confidence":null,"candidates":[],"jev_error":null});
    if let Some(id) = id.filter(|id| !id.is_empty()) {
        if !object(&syns).contains_key(id) {
            bail!("없는 시놉시스 전략: {id} (meta-slide synopsis)");
        }
        r["synopsis"] = json!(id);
        r["how"] = json!("user");
    } else if let Some(id) = fm["synopsis"]
        .as_str()
        .filter(|id| object(&syns).contains_key(*id))
    {
        r["synopsis"] = json!(id);
        r["how"] = json!("outline");
    } else if let Some(hit) = hit.filter(|h| object(&syns).contains_key(strv(&h["synopsis"]))) {
        r["synopsis"] = hit["synopsis"].clone();
        r["how"] = json!(format!("series:{}", series.unwrap()));
    } else if let Some(j) = jev {
        let opts = object(&syns)
            .iter()
            .map(|(k, s)| (k.clone(), json!(synopsis_desc(s))))
            .collect::<Map<_, _>>();
        let q = json!({"q":choice("이 발표 원고(스크립트·대본·메모)를 슬라이드로 만들 때 가장 맞는 시놉시스(장 구성) 전략을 하나 고른다. 발표 목적(결정 요청·보고·판매·투자 유치·교육·관점 전환·비전 선포·기념)·듣는 사람·원고의 재료(수치 분석·개인 이야기·제품·연구 결과)·발표 형식(길이·자리)으로 판단한다. 원고에 보이는 신호 낱말도 참고한다.",Value::Object(opts))});
        match j.ask(&json!({"script":script_excerpt(text,6000)}), &q, 90) {
            Ok(a) => {
                let (ch, conf) = j.choice_of(&a, "q");
                if let Some(ch) = ch.filter(|ch| object(&syns).contains_key(ch)) {
                    r["synopsis"] = json!(ch);
                    r["how"] = json!("jev");
                    r["confidence"] = json!(round3(conf));
                    r["candidates"] = json!(
                        ranked(&a["q"]["probabilities"])
                            .into_iter()
                            .take(n.max(1))
                            .filter(|(k, _)| object(&syns).contains_key(k))
                            .map(
                                |(k, p)| json!({"slug":k,"p":round3(p),"name":syns[&k]["name_ko"]})
                            )
                            .collect::<Vec<_>>()
                    );
                }
            }
            Err(e) => r["jev_error"] = json!(error(&e, 200)),
        }
    }
    if !truth(&r["synopsis"]) {
        r["synopsis"] = json!(if object(&syns).contains_key("bluf-report") {
            "bluf-report"
        } else {
            object(&syns).keys().next().unwrap()
        });
        r["how"] = json!("default");
    }
    let s = &syns[strv(&r["synopsis"])];
    r["name"] = s["name_ko"].clone();
    if array(&r["candidates"]).is_empty() {
        r["candidates"] = json!([{"slug":s["slug"],"p":null,"name":s["name_ko"]}]);
    }
    Ok(r)
}
pub fn synopsis_recipe(s: &Value) -> String {
    let k = syn_knobs(Some(s));
    let summ = match strv(&k["summary"]) {
        "front" => "앞(첫 세 장 안)",
        "end" => "끝",
        "none" => "요구하지 않음",
        other => other,
    };
    let mut lines = vec![
        format!(
            "■ {}  [{} · {}]",
            strv(&s["name_ko"]),
            strv(&s["slug"]),
            strv(&s["family"])
        ),
        format!("  {}", strv(&s["tagline_ko"])),
    ];
    if truth(&s["inspired_by"]) {
        lines.push(format!("  본보기: {}", strv(&s["inspired_by"])));
    }
    lines.extend([
        format!("  어울림: {}", strv(&s["best_for_ko"])),
        format!("  피할 곳: {}", strv(&s["avoid_for_ko"])),
        String::new(),
        format!("[헤드라인 문체] {}", strv(&s["headline_style"])),
        String::new(),
        "[장 구성 — 이 순서로 원고를 옮긴다 · * 는 꼭 있어야 할 단계]".into(),
    ]);
    let mut sec = &Value::Null;
    for (i, b) in array(&s["beats"]).iter().enumerate() {
        if &b["section"] != sec {
            sec = &b["section"];
            lines.push(format!("  # {}", display(sec)));
        }
        let cnt = if truth(&b["count"]) {
            format!(" · {}", strv(&b["count"]))
        } else {
            String::new()
        };
        lines.push(format!(
            "  {:>2}. {}{} {{{}}}{cnt} — {}",
            i + 1,
            if truth(&b["required"]) { "*" } else { " " },
            strv(&b["name"]),
            strv(&b["layout"]),
            strv(&b["goal"])
        ));
    }
    lines.extend([String::new(), "[장 규칙]".into()]);
    lines.extend(
        array(&s["rules_ko"])
            .iter()
            .map(|r| format!("  - {}", strv(r))),
    );
    let image = if truth(&k["image_ratio_min"]) {
        format!(
            " · 사진 장 {}% 이상",
            (number(&k["image_ratio_min"]) * 100.0) as i64
        )
    } else {
        String::new()
    };
    let hint = &s["template_hints"];
    let scheme = if truth(&hint["scheme"]) {
        format!(" · 바탕 {}", strv(&hint["scheme"]))
    } else {
        String::new()
    };
    lines.extend([String::new(),format!("[점검 기준] 헤드라인 {}자 · 근거 {}개 · 본문 {}자 · 요약 {summ} · 인포그래픽 적합 {} 이상{image}",display(&k["max_headline_chars"]),display(&k["max_bullets"]),display(&k["max_body_chars"]),display(&k["ig_min"])),format!("[선호 레이아웃] {}",join(&s["layout_prefer"]," · ")),format!("[어울리는 덱] {}{scheme}",strv(&hint["style_ko"])),format!("[출처] {}",strv(&s["source_ko"]))]);
    lines.join("\n")
}
pub fn synopsis_skeleton(s: &Value, meta: &Value) -> String {
    let date = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut head = vec![
        "---".into(),
        format!("title: {}", fallback(meta, "title", "발표 제목")),
        format!("subtitle: {}", fallback(meta, "subtitle", "")),
        format!(
            "presenter: {}",
            fallback(meta, "presenter", "발표자 · 이 문서의 핵심 한 문장")
        ),
        format!("audience: {}", fallback(meta, "audience", "듣는 사람")),
        format!("date: {}", fallback(meta, "date", &date)),
        format!("synopsis: {}", strv(&s["slug"])),
        "---".into(),
    ];
    let mut sec = &Value::Null;
    for b in array(&s["beats"]) {
        if &b["section"] != sec {
            sec = &b["section"];
            head.extend([String::new(), format!("# {}", display(sec))]);
        }
        head.push(format!(
            "## 「{}」 {} {{{}}}",
            strv(&b["name"]),
            strv(&b["goal"]),
            strv(&b["layout"])
        ));
        head.push(
            format!(
                " > 비트 {}{}{} — 헤드라인을 원고의 결론 문장으로 바꾼다",
                strv(&b["id"]),
                if truth(&b["required"]) { " · 꼭" } else { "" },
                if truth(&b["count"]) {
                    format!(" · {}", strv(&b["count"]))
                } else {
                    String::new()
                }
            )
            .trim_start()
            .to_owned(),
        );
    }
    head.join("\n") + "\n"
}
pub fn command(args: &[String]) -> Result<()> {
    let syns = crate::synopses()?;
    let pos = crate::positional(args);
    if pos.is_empty() {
        if has(args, "--json") {
            let v = object(&syns)
                .iter()
                .map(|(k, s)| {
                    (
                        k.clone(),
                        json!({"name":s["name_ko"],"family":s["family"],"tagline":s["tagline_ko"]}),
                    )
                })
                .collect::<Map<_, _>>();
            println!("{}", crate::dump(&Value::Object(v), true));
            return Ok(());
        }
        let mut fams: MapList = MapList::new();
        for s in object(&syns).values() {
            fams.entry(strv(&s["family"]).into())
                .or_default()
                .push(s.clone());
        }
        println!(
            "시놉시스 전략 {}종 — 자세히: meta-slide synopsis <전략>",
            object(&syns).len()
        );
        for (fam, ss) in fams {
            println!("\n[{fam}]");
            for s in ss {
                let ins = if truth(&s["inspired_by"]) {
                    format!("  ← {}", strv(&s["inspired_by"]))
                } else {
                    String::new()
                };
                println!("  {:28} {}{ins}", strv(&s["slug"]), strv(&s["name_ko"]));
            }
        }
        return Ok(());
    }
    if let Some(s) = object(&syns)
        .get(pos[0])
        .filter(|_| !Path::new(pos[0]).is_file())
    {
        if has(args, "--json") {
            println!("{}", crate::dump(s, true));
        } else {
            println!("{}", synopsis_recipe(s));
            println!("\n[예시 개요 — 같은 주제(약국 재고 자동 발주)를 이 전략으로]");
            println!(
                "{}",
                strv(&s["example"])
                    .lines()
                    .map(|l| format!("  {l}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
        }
        return Ok(());
    }
    let text = read_arg(pos[0])?;
    if py_trim(&text).is_empty() {
        bail!("원고가 비었습니다 — 파일·문장·- (stdin)");
    }
    let n = crate::opt(args, "--n")
        .unwrap_or("3")
        .parse::<isize>()?
        .max(1) as usize;
    let mut r = pick_synopsis(
        &text,
        crate::opt(args, "--synopsis"),
        !has(args, "--no-jev"),
        crate::opt(args, "--series"),
        crate::opt(args, "--history"),
        n,
    )?;
    let s = &syns[strv(&r["synopsis"])];
    if let Some(sk) = crate::opt(args, "--skeleton") {
        if Path::new(sk).exists() && !has(args, "--force") {
            bail!("{sk} 가 이미 있습니다 — 다른 경로나 --force");
        }
        std::fs::write(sk, synopsis_skeleton(s, &parse_front_matter(&text).0))?;
        r["skeleton"] = json!(crate::absolute(Path::new(sk))?.to_string_lossy());
    }
    if has(args, "--json") {
        r["recipe"] = Value::Object(
            SYN_FIELDS
                .iter()
                .map(|k| ((*k).into(), s[*k].clone()))
                .collect(),
        );
        println!("{}", crate::dump(&r, true));
        return Ok(());
    }
    let conf = if !r["confidence"].is_null() {
        format!(" 확신 {}", display(&r["confidence"]))
    } else {
        String::new()
    };
    println!(
        "시놉시스 전략: {} ({}) — 경로 {}{conf}",
        strv(&r["synopsis"]),
        strv(&r["name"]),
        strv(&r["how"])
    );
    if array(&r["candidates"]).len() > 1 {
        println!(
            "후보: {}",
            array(&r["candidates"])
                .iter()
                .map(|c| format!("{} {}", strv(&c["slug"]), display(&c["p"])))
                .collect::<Vec<_>>()
                .join(" · ")
        );
    }
    if truth(&r["jev_error"]) {
        eprintln!("Jev 실패로 기본값 사용: {}", strv(&r["jev_error"]));
    }
    println!("\n{}", synopsis_recipe(s));
    if truth(&r["skeleton"]) {
        println!("\n빈 개요: {}", strv(&r["skeleton"]));
    }
    println!(
        "\n다음: 원고를 위 장 구성대로 개요.md 에 옮긴다(머리말 synopsis: {}) → meta-slide outline 개요.md → pick 개요.md",
        strv(&r["synopsis"])
    );
    Ok(())
}
