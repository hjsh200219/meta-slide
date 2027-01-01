use super::*;

pub fn parse_outline(text: &str) -> (Value, Value, Vec<Value>) {
    let (meta, start) = parse_front_matter(text);
    let mut sections = Vec::new();
    let mut slides: Vec<Value> = Vec::new();
    let mut section = Value::Null;
    let tag_re = Regex::new(r"\{([\p{L}\p{N}_=-]+)\}[\s\x1c-\x1f]*$").unwrap();
    for raw in py_lines(&text[start..]) {
        let line = raw.trim_end_matches(py_whitespace);
        if let Some(rest) = line.strip_prefix("## ") {
            let mut headline = py_trim(rest).to_owned();
            let tag = tag_re.captures(&headline).map(|c| {
                let end = c.get(0).unwrap().start();
                (c[1].replace("layout=", ""), end)
            });
            if let Some((_, end)) = &tag {
                headline = py_trim(&headline[..*end]).to_owned();
            }
            slides.push(json!({"n":slides.len()+1,"section":section,"headline":headline,"tag":tag.map(|(t,_)|t),"body":[],"notes":[]}));
        } else if let Some(rest) = line.strip_prefix("# ") {
            section = json!(py_trim(rest));
            sections.push(section.clone());
        } else if let Some(s) = slides.last_mut() {
            if line.starts_with('>') {
                s["notes"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(py_trim(line.trim_start_matches(['>', ' ']))));
            } else if !py_trim(line).is_empty() {
                s["body"].as_array_mut().unwrap().push(json!(py_trim(line)));
            }
        }
    }
    (meta, json!(sections), slides)
}

pub fn check_outline(
    meta: &Value,
    sections: &Value,
    slides: &[Value],
    synopsis: Option<&Value>,
) -> Vec<Value> {
    let knobs = syn_knobs(synopsis);
    let by = synopsis
        .map(|s| {
            format!(
                " — {} 기준",
                strv(&s["name_ko"]).split('(').next().unwrap_or("").trim()
            )
        })
        .unwrap_or_default();
    let mut issues = Vec::new();
    let mut add = |level: &str, code: &str, msg: String, n: Value| {
        issues.push(json!({"level":level,"code":code,"msg":msg,"slide":n}))
    };
    if !truth(&meta["title"]) {
        add(
            "warn",
            "no-title",
            "머리말에 title 이 없습니다 — 표지 제목".into(),
            Value::Null,
        );
    }
    if !truth(&meta["presenter"]) && !truth(&meta["intent"]) {
        add("warn","no-intent","프리젠터 의도(presenter/intent)가 없습니다 — 「이 문서의 핵심이 무엇인가?」를 먼저 적는다(p75)".into(),Value::Null);
    }
    if slides.len() >= 8 && array(sections).len() < 2 {
        add(
            "warn",
            "no-dividers",
            format!(
                "{}장인데 간지(# 장 제목)가 {}개 — 흐름을 크게 나누고 간지로 표시한다(p76)",
                slides.len(),
                array(sections).len()
            ),
            Value::Null,
        );
    }
    let quotation = Regex::new(r#"[「“"][^」”"]*[」”"][.!?]*[\s\x1c-\x1f]*$"#).unwrap();
    let sentence = Regex::new(r#"[가-힣](다|요|까|죠)[.!?…]*[」』"'”’)]*$"#).unwrap();
    let exceptions = Regex::new(r"(바다|캐나다|판다|아이다)[.!?]*$").unwrap();
    let bullet = Regex::new(r"^([-*•]|\d+[.)])[\s\x1c-\x1f]").unwrap();
    let relative = Regex::new(r"작년|올해|지난해|금년").unwrap();
    let year = Regex::new(r"(19|20)[0-9]{2}").unwrap();
    for s in slides {
        let h = strv(&s["headline"]);
        let n = s["n"].clone();
        if h.is_empty() {
            add("error", "no-headline", "헤드라인이 비었습니다".into(), n);
            continue;
        }
        let core = quotation.replace(h, "");
        let core = py_trim(&core);
        if s["tag"] != "quote"
            && !core.is_empty()
            && sentence.is_match(core)
            && !exceptions.is_match(core)
        {
            add("warn","sentence-headline","헤드라인이 서술형(~다·~요)으로 끝납니다 — 명사형으로 끝낸다: ~개·~몰림·~필요·~감소(2026-12-08 사용자 지시)".into(),n.clone());
        }
        let chars = h.chars().count();
        if chars > uint(&knobs["max_headline_chars"]) {
            add(
                "warn",
                "long-headline",
                format!(
                    "헤드라인 {chars}자(기준 {}자{by}) — 두 줄을 넘기면 핵심 줄만 크게, 세 줄이면 점층(p190~191)",
                    display(&knobs["max_headline_chars"])
                ),
                n.clone(),
            );
        }
        let body = array(&s["body"]);
        let has_relative = |line: &str| relative.is_match(line) && !year.is_match(line);
        if s["tag"] != "quote"
            && (has_relative(h) || body.iter().any(|b| has_relative(strv(b))))
            && std::iter::once(h)
                .chain(body.iter().map(strv))
                .any(|line| line.chars().any(|c| c.is_ascii_digit()))
        {
            add("warn","relative-period","수치 비교에는 작년·올해 대신 실제 연도와 분기를 적으세요. 진행 중인 기간은 집계 기준일과 실적·추정 여부를 표시하세요.".into(),n.clone());
        }
        let bullets = body.iter().filter(|b| bullet.is_match(strv(b))).count();
        if bullets > uint(&knobs["max_bullets"]) {
            add(
                "warn",
                "too-many-points",
                format!(
                    "근거 {bullets}개(기준 {}개{by}) — 1 slide 1 idea: 핵심만 강조, 나머지는 박스·다음 장·노트로(p79)",
                    display(&knobs["max_bullets"])
                ),
                n.clone(),
            );
        }
        if body.iter().filter(|b| strv(b).starts_with('|')).count() >= 2 {
            add(
                "info",
                "table",
                "표가 있습니다 — 가능하면 그래프로, 안 되면 선을 최소화(p228)".into(),
                n.clone(),
            );
        }
        let words: usize = body.iter().map(|b| strv(b).chars().count()).sum();
        if words > uint(&knobs["max_body_chars"]) {
            add(
                "warn",
                "dense",
                format!(
                    "본문 {words}자(기준 {}자{by}) — 프리젠터가 말할 것을 노트(>)로 옮긴다",
                    display(&knobs["max_body_chars"])
                ),
                n,
            );
        }
    }
    if let Some(last) = slides.last() {
        let mut pattern = "요약|정리|결론|summary|오늘 드린".to_owned();
        if truth(&knobs["summary_words"]) {
            pattern.push('|');
            pattern.push_str(strv(&knobs["summary_words"]));
        }
        let sum = Regex::new(&format!("(?i){pattern}")).unwrap();
        let beats = synopsis.map(|s| array(&s["beats"])).unwrap_or(&[]);
        let last_sec = beats.last().map(|b| &b["section"]);
        let mut end_tags = vec!["summary"];
        if synopsis.is_some() {
            end_tags.push("closing");
            for b in beats {
                if Some(&b["section"]) == last_sec {
                    end_tags.push(strv(&b["layout"]));
                }
            }
        }
        let mut front_tags = vec!["summary"];
        if let Some(b) = beats.first() {
            front_tags.push(strv(&b["layout"]));
        }
        let is_sum = |s: &Value, tags: &[&str]| {
            tags.contains(&strv(&s["tag"])) || sum.is_match(strv(&s["headline"]))
        };
        if knobs["summary"] == "front" {
            if !slides.iter().take(3).any(|s| is_sum(s, &front_tags)) {
                add(
                    "warn",
                    "no-front-summary",
                    format!(
                        "첫 세 장 안에 결론·요약 장이 없습니다{by} — 결론을 먼저 말한다. ## 헤드라인 {{summary}}"
                    ),
                    slides[0]["n"].clone(),
                );
            }
        } else if knobs["summary"] == "end"
            && !slides[slides.len().saturating_sub(3)..]
                .iter()
                .any(|s| is_sum(s, &end_tags))
        {
            add(
                "warn",
                "no-summary",
                format!(
                    "끝에 요약 장이 없습니다{by} — 마지막으로 요약하라(p82). ## 헤드라인 {{summary}}"
                ),
                last["n"].clone(),
            );
        }
        let ratio = number(&knobs["image_ratio_min"]);
        if ratio != 0.0 {
            let imgs = slides.iter().filter(|s| s["tag"] == "image").count();
            if imgs as f64 / (slides.len() as f64) < ratio {
                add(
                    "info",
                    "few-images",
                    format!(
                        "사진·화면 장 {imgs}/{}장{by} — 이 전략은 {}% 이상이 사진 장이다({{image}})",
                        slides.len(),
                        (ratio * 100.0) as i64
                    ),
                    Value::Null,
                );
            }
        }
    }
    issues
}

fn fallback(want: &str) -> &'static [&'static str] {
    match want {
        "table" => &["chart", "compare", "points"],
        "chart" => &["number", "diagram", "points"],
        "number" => &["statement", "chart"],
        "timeline" => &["diagram", "points"],
        "diagram" => &["points", "compare"],
        "compare" => &["points", "diagram"],
        "quote" => &["statement", "divider"],
        "image" => &["statement", "points"],
        "team" => &["points", "diagram"],
        "summary" => &["points", "statement"],
        "agenda" => &["points", "summary"],
        "statement" => &["divider", "quote", "points"],
        "divider" => &["statement", "cover"],
        "closing" => &["statement", "cover", "divider"],
        "points" => &["diagram", "statement"],
        "cover" => &["divider", "statement"],
        _ => &[],
    }
}
pub fn map_layouts(slides: &[Value], template: &Value, judged: Option<&[Value]>) -> Vec<Value> {
    let mut by: MapList = MapList::new();
    for x in array(&template["layouts"]) {
        by.entry(strv(&x["layout"]).into())
            .or_default()
            .push(x.clone());
    }
    let mut used = std::collections::HashMap::new();
    slides.iter().map(|s|{
        let j=judged.unwrap_or(&[]).iter().find(|j|j["n"]==s["n"]);
        let want=if truth(&s["tag"]){strv(&s["tag"])}else{j.and_then(|j|j["layout"].as_str()).filter(|v|!v.is_empty()).unwrap_or("points")};
        let chain=std::iter::once(want).chain(fallback(want).iter().copied()).chain(["points","statement"]);
        let got=chain.filter_map(|w|by.get(w).map(|ls|(w,ls))).next().map(|(w,ls)|{let k=used.entry(w.to_owned()).or_insert(0usize);let got=ls[*k%ls.len()].clone();*k+=1;got});
        json!({"n":s["n"],"want":want,"use":got.as_ref().map(|g|g["layout"].clone()),"template_slide":got.as_ref().map(|g|uint(&g["i"])+1),"label":got.as_ref().map(|g|g["label"].clone())})
    }).collect()
}

pub fn beat_issues(syn: &Value, judged: &[Value]) -> Vec<Value> {
    let beats = array(&syn["beats"]);
    let seen = judged
        .iter()
        .filter_map(|j| {
            let id = strv(&j["beat"]);
            (number(&j["beat_confidence"]) >= 0.35 && beats.iter().any(|b| b["id"] == id))
                .then_some(id)
        })
        .collect::<Vec<_>>();
    if seen.is_empty() {
        return vec![];
    }
    let mut issues = vec![];
    let missing = beats
        .iter()
        .filter(|b| truth(&b["required"]) && !seen.contains(&strv(&b["id"])))
        .map(|b| strv(&b["name"]))
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        issues.push(json!({"level":"warn","code":"beat-missing","slide":null,"msg":format!("「{}」의 꼭 있어야 할 단계가 안 보입니다: {} — 원고에서 찾아 장을 더하거나 다른 전략(meta-slide synopsis)",strv(&syn["name_ko"]),missing.join(", "))}));
    }
    let mut firsts = vec![];
    for x in seen {
        if !firsts.contains(&x) {
            firsts.push(x);
        }
    }
    let mut sorted = firsts.clone();
    sorted.sort_by_key(|id| beats.iter().position(|b| b["id"] == *id).unwrap());
    if firsts != sorted {
        let names = |ids: &[&str]| {
            ids.iter()
                .map(|id| strv(&beats.iter().find(|b| b["id"] == *id).unwrap()["name"]))
                .collect::<Vec<_>>()
                .join(" → ")
        };
        issues.push(json!({"level":"info","code":"beat-order","slide":null,"msg":format!("단계가 처음 나오는 순서가 전략과 다릅니다: {} (전략 순서: {})",names(&firsts),names(&sorted))}));
    }
    issues
}
