use super::*;
const MOODS: [(&str, &str); 7] = [
    (
        "blue",
        "남색·파랑 바탕에 밝은 글자. 법률·금융·의료·공공·B2B 처럼 신뢰가 먼저인 발표",
    ),
    (
        "ink",
        "크림·흰색 같은 밝은 바탕에 짙은 글자와 포인트 한 색. 읽을 글이 많은 보고·교육·회사 소개",
    ),
    (
        "deep",
        "짙은 초록·버건디·갈색 같은 깊은 바탕에 크림 글자. 고급 브랜드·문화·부동산·식음료",
    ),
    (
        "black",
        "검정 바탕에 선명한 포인트 한 색. 기술 제품·신제품 공개·개발자 행사",
    ),
    ("soft", "파스텔·연한 바탕. 뷰티·생활·육아·콘텐츠"),
    (
        "vivid",
        "빨강·주황·노랑·보라처럼 센 색이 바탕을 덮는다. 행사·캠페인·광고",
    ),
    (
        "mid",
        "올리브·청록·흙색 같은 차분한 중간 톤. 공예·카페·자연·지역",
    ),
];
fn template_desc(t: &Value) -> String {
    cut(
        &format!(
            "{}: {} | 어울림: {} | 분위기 {} | 어조 {} | 격식 {} | 밀도 {} | 바탕 {} | 포인트 색 {}개 | 피할 곳: {}",
            display(&t["name"]),
            strv(first_truth(&t["tagline_ko"], &t["tagline"])),
            strv(first_truth(&t["best_for_ko"], &t["best_for"])),
            join(&t["mood"], ", "),
            join(&t["tone"], ", "),
            display(t.get("formality").unwrap_or(&json!(""))),
            display(t.get("density").unwrap_or(&json!(""))),
            strv(&t["scheme"]),
            display(t.get("accents").unwrap_or(&json!("?"))),
            display(t.get("avoid_for").unwrap_or(&json!("")))
        ),
        600,
    )
}
fn font_options(fonts: &Value, role: &str, tpl: &Value) -> Value {
    let tone = format!("{} {}", join(&tpl["mood"], " "), join(&tpl["tone"], " ")).to_lowercase();
    let playful = [
        "playful",
        "handmade",
        "handwritten",
        "whimsical",
        "cute",
        "craft",
    ]
    .iter()
    .any(|w| tone.contains(w));
    Value::Object(
        object(fonts)
            .iter()
            .filter(|(_, f)| {
                if role == "title" {
                    matches!(strv(&f["role"]), "title" | "both")
                } else {
                    matches!(strv(&f["role"]), "body" | "both")
                        && !(f["kind"] == "hand" && !playful)
                        && !(f["kind"] == "mono"
                            && !["terminal", "geeky", "retro-tech"]
                                .iter()
                                .any(|w| tone.contains(w)))
                }
            })
            .map(|(k, f)| (k.clone(), f.clone()))
            .collect(),
    )
}
// Keep explicit IDs intact. Compare every role, in order, so swapping foreground
// and background or changing just the accent remains a distinct choice.
#[derive(Default)]
struct PaletteSet(Vec<Vec<[u8; 3]>>);

impl PaletteSet {
    fn insert(&mut self, colors: &[&str]) -> bool {
        let rgb: Vec<_> = colors
            .iter()
            .map(|color| [1, 3, 5].map(|p| u8::from_str_radix(&color[p..p + 2], 16).unwrap()))
            .collect();
        if self.0.iter().any(|prev| {
            prev.len() == rgb.len()
                && prev
                    .iter()
                    .flatten()
                    .zip(rgb.iter().flatten())
                    .all(|(a, b)| a.abs_diff(*b) <= 12)
        }) {
            return false;
        }
        self.0.push(rgb);
        true
    }
}

#[test]
fn palette_order_and_near_duplicates() {
    let mut set = PaletteSet::default();
    assert!(set.insert(&["#001122", "#FFFFFF"]));
    assert!(!set.insert(&["#001122", "#FFFFFF"]));
    assert!(!set.insert(&["#0C1122", "#F3FFFF"]));
    assert!(set.insert(&["#FFFFFF", "#001122"]));
    assert!(set.insert(&["#001122", "#FFFFFF", "#FF5500"]));
}
pub(super) fn color_options(tpl: &Value) -> Result<Value> {
    use crate::deck::contrast;
    let cs = crate::deck::colors()?;
    let mut candidates: Vec<_> = object(&cs).iter().collect();
    candidates.sort_by_key(|(_, c)| !truth(&c["pick"]));
    let mut seen = PaletteSet::default();
    let mut out = json!({});
    for (id, c) in candidates {
        let bg = strv(&c["bg"]);
        if ((tpl["scheme"] == "light" || tpl["scheme"] == "dark") && c["scheme"] != tpl["scheme"])
            || contrast(strv(&c["fg"]), bg) < 7.
            || contrast(strv(&c["primary"]), bg) < 3.
            || contrast(strv(&c["accent"]), bg) < 3.
        {
            continue;
        }
        let roles = if let Some(colors) = c["colors"].as_array() {
            if contrast(strv(&c["secondary"]), bg) < 3. {
                continue;
            }
            colors.iter().map(strv).collect::<Vec<_>>()
        } else {
            ["bg", "fg", "primary", "secondary", "accent"]
                .map(|r| strv(&c[r]))
                .to_vec()
        };
        if seen.insert(&roles) {
            out[id] = c.clone();
        }
    }
    Ok(out)
}
fn color_desc(c: &Value) -> String {
    cut(
        &format!(
            "{} — 주색 {} · 강조 {} · 보조 {} · {} 바탕 · {}",
            strv(&c["name"]),
            crate::deck::hue_word(strv(&c["primary"])),
            crate::deck::hue_word(strv(&c["accent"])),
            crate::deck::hue_word(strv(&c["secondary"])),
            if c["scheme"] == "dark" {
                "어두운"
            } else {
                "밝은"
            },
            strv(&c["notes"])
        ),
        300,
    )
}
fn hash_mod(seed: &str, modulus: usize) -> usize {
    Sha256::digest(seed.as_bytes())
        .iter()
        .fold(0usize, |r, b| (r * 256 + usize::from(*b)) % modulus)
}
fn pick_mix(
    jev: &dyn Jev,
    state: &Value,
    mood: &str,
    options: &Value,
    seed: &str,
    n: usize,
) -> (Vec<String>, Option<String>) {
    let mut groups: MapList = MapList::new();
    for (k, c) in object(options) {
        if c["mood"] == mood {
            let words = array(&c["words"]);
            let title = format!(
                "{} 바탕 · {}",
                display(&words[0]),
                if words.len() > 2 {
                    format!("{} 강조", display(&words[2]))
                } else {
                    "강조색 없음(두 색)".into()
                }
            );
            groups.entry(title).or_default().push(json!(k));
        }
    }
    let mut names = groups.keys().cloned().collect::<Vec<_>>();
    names.sort_by_key(|g| Sha256::digest(format!("{seed}{g}").as_bytes()).to_vec());
    let mut err = None;
    if names.len() > 1 {
        let crit = Value::Object(
            names
                .iter()
                .take(200)
                .enumerate()
                .map(|(i, g)| (format!("c{i}"), json!(g)))
                .collect(),
        );
        let result = (|| -> Result<Vec<String>> {
            let ans=jev.ask(state,&json!({"mix":choice("이 발표 자료의 주제·청중·분위기에 가장 맞는 바탕색과 강조색 조합을 하나 고른다.",crit.clone())}),60)?;
            let top = jev.choice_of(&ans, "mix").0;
            let top = top
                .filter(|top| object(&crit).contains_key(top))
                .ok_or_else(|| anyhow::anyhow!("ValueError: 보기에 없는 답"))?;
            let mut keys = object(&crit).keys().collect::<Vec<_>>();
            keys.sort_by(|a, b| {
                (*a != &top).cmp(&(*b != &top)).then_with(|| {
                    number(&ans["mix"]["probabilities"][*b])
                        .total_cmp(&number(&ans["mix"]["probabilities"][*a]))
                })
            });
            Ok(keys
                .into_iter()
                .map(|c| strv(&crit[c]).to_owned())
                .collect())
        })();
        match result {
            Ok(v) => names = v,
            Err(e) => err = Some(format!("mix: {}", error(&e, 160))),
        }
    }
    let out = names
        .iter()
        .take(n)
        .map(|g| {
            let ks = &groups[g];
            let picked = ks
                .iter()
                .filter(|k| truth(&options[strv(k)]["pick"]))
                .collect::<Vec<_>>();
            let ks = if picked.is_empty() {
                ks.iter().collect::<Vec<_>>()
            } else {
                picked
            };
            strv(ks[hash_mod(seed, ks.len())]).to_owned()
        })
        .collect();
    (out, err)
}
type RankedChoice = (Option<String>, f64, Vec<(String, f64)>);

fn big_choice(
    jev: &dyn Jev,
    state: &Value,
    ins: &str,
    options: &Value,
    timeout: u64,
) -> Result<RankedChoice> {
    let keys = object(options).keys().collect::<Vec<_>>();
    if keys.len() <= 200 {
        let a = jev.ask(state, &json!({"q":choice(ins,options.clone())}), timeout)?;
        let (ch, c) = jev.choice_of(&a, "q");
        return Ok((ch, c, ranked(&a["q"]["probabilities"])));
    }
    let groups = keys.chunks(150).collect::<Vec<_>>();
    let qs = Value::Object(
        groups
            .iter()
            .enumerate()
            .map(|(i, g)| {
                (
                    format!("g{i}"),
                    choice(
                        ins,
                        Value::Object(
                            g.iter()
                                .map(|k| ((*k).clone(), options[*k].clone()))
                                .collect(),
                        ),
                    ),
                )
            })
            .collect(),
    );
    let a = jev.ask(state, &qs, timeout)?;
    let mut finals = Vec::new();
    for i in 0..groups.len() {
        for (k, _) in ranked(&a[format!("g{i}")]["probabilities"])
            .into_iter()
            .take(6)
        {
            if object(options).contains_key(&k) && !finals.contains(&k) {
                finals.push(k);
            }
        }
    }
    if finals.is_empty() {
        finals = keys.into_iter().take(200).cloned().collect();
    }
    big_choice(
        jev,
        state,
        ins,
        &Value::Object(
            finals
                .into_iter()
                .map(|k| {
                    let v = options[&k].clone();
                    (k, v)
                })
                .collect(),
        ),
        timeout,
    )
}
#[derive(Default)]
pub(super) struct PickOptions<'a> {
    pub scheme: Option<&'a str>,
    pub template: Option<&'a str>,
    pub exclude: Vec<&'a str>,
    pub title_font: Option<&'a str>,
    pub body_font: Option<&'a str>,
    pub color: Option<&'a str>,
    pub n: usize,
    pub series: Option<&'a str>,
    pub history: Option<&'a str>,
    pub synopsis: Option<&'a str>,
}
pub(super) fn pick_result(
    text: &str,
    opts: PickOptions<'_>,
    jev: Option<&dyn Jev>,
) -> Result<Value> {
    let mut title_font = opts.title_font.filter(|s| !s.is_empty()).map(str::to_owned);
    let mut body_font = opts.body_font.filter(|s| !s.is_empty()).map(str::to_owned);
    let mut color = opts.color.filter(|s| !s.is_empty()).map(str::to_owned);
    let templates = crate::templates()?;
    let syns = crate::synopses()?;
    let fm = parse_front_matter(text).0;
    let syn_id = opts
        .synopsis
        .filter(|s| !s.is_empty())
        .or_else(|| fm["synopsis"].as_str())
        .unwrap_or("");
    let syn = object(&syns).get(syn_id);
    let empty = json!({});
    let hint = syn.map(|s| &s["template_hints"]).unwrap_or(&empty);
    let fonts = crate::fonts()?;
    let colors = crate::deck::colors()?;
    let cands = Value::Object(
        object(&templates)
            .iter()
            .filter(|(k, t)| {
                !opts.exclude.contains(&k.as_str())
                    && opts
                        .scheme
                        .filter(|s| !s.is_empty())
                        .is_none_or(|scheme| t["scheme"] == scheme || t["scheme"] == "mixed")
            })
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    );
    if object(&cands).is_empty() {
        bail!("조건에 맞는 템플릿이 없습니다(--scheme·--exclude 확인)");
    }
    let mut r = json!({"how":null,"template":null,"template_confidence":null,"candidates":[],"color":null,"color_how":null,"color_suggestions":[],"title_font":null,"body_font":null,"font_how":null,"jev_error":null,"synopsis":syn.map(|s|s["slug"].clone())});
    let rows = history_at(opts.history)?;
    let hit = series_hit(opts.series, &rows);
    if let Some(id) = opts.template.filter(|s| !s.is_empty()) {
        if !object(&templates).contains_key(id) {
            bail!("없는 템플릿: {id} (meta-slide templates)");
        }
        r["template"] = json!(id);
        r["how"] = json!("user");
    } else if let Some(hit) = hit.filter(|h| object(&templates).contains_key(strv(&h["template"])))
    {
        r["template"] = hit["template"].clone();
        r["how"] = json!(format!("series:{}", opts.series.unwrap()));
        title_font = title_font.or_else(|| hit["title_font"].as_str().map(str::to_owned));
        body_font = body_font.or_else(|| hit["body_font"].as_str().map(str::to_owned));
        color = color.or_else(|| hit["color"].as_str().map(str::to_owned));
    } else if let Some(j) = jev {
        let mut state = json!({"brief":cut(text,6000)});
        if let Some(s) = syn {
            let lays = crate::layouts();
            let pref = array(&s["layout_prefer"])
                .iter()
                .filter_map(|l| lays.get(strv(l)))
                .map(|v| strv(v).split(" — ").next().unwrap_or(""))
                .collect::<Vec<_>>()
                .join(", ");
            state["synopsis"] = json!(format!(
                "{} — {} | 어울리는 덱: {} | 자주 쓰는 장: {pref}",
                strv(&s["name_ko"]),
                strv(&s["tagline_ko"]),
                strv(&hint["style_ko"])
            ));
        }
        let ins = format!(
            "이 발표 자료의 브리프(목적·청중·내용)에 가장 잘 맞는 슬라이드 템플릿을 하나 고른다. 발표 목적·청중·분위기·격식·내용 밀도로 판단한다. 메시지를 가리지 않는 바탕(단색 + 포인트 한 색)을 가진 템플릿이 같은 조건이면 낫다.{}",
            if syn.is_some() {
                " 시놉시스 전략이 주어지면 그 전략의 화면 성격(글 밀도·사진 비중·자주 쓰는 장)을 잘 담는 템플릿을 고른다."
            } else {
                ""
            }
        );
        let options = Value::Object(
            object(&cands)
                .iter()
                .map(|(k, t)| (k.clone(), json!(template_desc(t))))
                .collect(),
        );
        match big_choice(j, &state, &ins, &options, 90) {
            Ok((ch, conf, rank)) => {
                if let Some(ch) = ch.filter(|ch| object(&cands).contains_key(ch)) {
                    r["template"] = json!(ch);
                    r["template_confidence"] = json!(round3(conf));
                    r["how"] = json!("jev");
                    r["candidates"]=json!(rank.into_iter().take(opts.n.max(1)).filter(|(k,_)|object(&templates).contains_key(k)).map(|(k,p)|json!({"slug":k,"p":round3(p),"name":templates[&k]["name"]})).collect::<Vec<_>>());
                }
            }
            Err(e) => r["jev_error"] = json!(format!("template: {}", error(&e, 200))),
        }
    }
    if !truth(&r["template"]) {
        let scheme = opts
            .scheme
            .filter(|s| !s.is_empty())
            .or_else(|| hint["scheme"].as_str());
        let slug = match scheme {
            Some("light") => "blue-professional",
            Some("mixed") => "signal",
            _ => "broadside",
        };
        r["template"] = json!(if object(&cands).contains_key(slug) {
            slug
        } else {
            object(&cands).keys().next().unwrap()
        });
        r["how"] = json!("default");
    }
    let tpl = &templates[strv(&r["template"])];
    if array(&r["candidates"]).is_empty() {
        r["candidates"] = json!([{"slug":tpl["slug"],"p":null,"name":tpl["name"]}]);
    }
    if title_font
        .as_deref()
        .is_some_and(|f| !object(&fonts).contains_key(f))
        || body_font
            .as_deref()
            .is_some_and(|f| !object(&fonts).contains_key(f))
    {
        bail!("없는 서체 id (meta-slide fonts)");
    }
    if color
        .as_deref()
        .is_some_and(|c| c != "template" && !object(&colors).contains_key(c))
    {
        bail!("없는 색 체계 id (meta-slide colors)");
    }
    let c_opts = color_options(tpl)?;
    let t_opts = font_options(&fonts, "title", tpl);
    let b_opts = font_options(&fonts, "body", tpl);
    if let Some(j) = jev {
        let typo = &tpl["typography"];
        let state = json!({"brief":cut(text,4000),"template":format!("{} — {}",strv(&tpl["name"]),strv(first_truth(&tpl["tagline_ko"],&tpl["tagline"]))),"template_colors":fallback(&tpl["palette"],"description",""),"template_typography":format!("제목 {} · 본문 {} · {}",strv(&typo["display"]),strv(&typo["body"]),strv(&typo["style"]))});
        let mut q = json!({});
        if color.as_deref().is_none() {
            let mut cs = json!({"template":cut(&format!("템플릿 원래 색 유지 — {}",strv(&tpl["palette"]["description"])),300)});
            for (k, c) in object(&c_opts) {
                if !truth(&c["mood"]) {
                    cs[k] = json!(color_desc(c));
                }
            }
            let mut moods = json!({});
            for (m, d) in MOODS {
                if let Some(c) = object(&c_opts).values().find(|c| c["mood"] == m) {
                    cs[format!("mix:{m}")] = json!(format!("{} — {d}", strv(&c["notes"])));
                    moods[m] = json!(d);
                }
            }
            q["color"] = choice(
                "이 발표 자료에 맞는 색 체계를 하나 고른다. 발표 주제의 업종·분야와 분위기에 맞고, 흑백 위에 포인트 한 색으로 강조하기 좋은 것. 템플릿 원래 색이 주제와 잘 맞으면 원래 색 유지를 고른다.",
                cs,
            );
            if object(&moods).len() > 1 {
                q["mood"] = choice(
                    "이 발표 자료의 업종·청중·분위기에 가장 맞는 배색 분위기를 하나 고른다.",
                    moods,
                );
            }
        }
        if title_font.as_deref().is_none() {
            q["title"] = choice(
                "이 발표 자료의 한글 제목 서체를 하나 고른다. 브리프의 분위기와 고른 템플릿의 영문 서체 성격(세리프·산세리프·손글씨·굵기)에 어울리는 것.",
                Value::Object(
                    object(&t_opts)
                        .iter()
                        .map(|(k, f)| {
                            (
                                k.clone(),
                                json!(format!("{} — {}", strv(&f["name"]), strv(&f["desc"]))),
                            )
                        })
                        .collect(),
                ),
            );
        }
        if body_font.as_deref().is_none() {
            q["body"] = choice(
                "이 발표 자료의 한글 본문 서체를 하나 고른다. 작은 글씨로도 잘 읽히고, 고른 템플릿의 영문 본문 서체 성격과 어울리는 것.",
                Value::Object(
                    object(&b_opts)
                        .iter()
                        .map(|(k, f)| {
                            (
                                k.clone(),
                                json!(format!("{} — {}", strv(&f["name"]), strv(&f["desc"]))),
                            )
                        })
                        .collect(),
                ),
            );
        }
        if !object(&q).is_empty() {
            let result = (|| -> Result<()> {
                let ans = j.ask(&state, &q, 60)?;
                if !q["color"].is_null() {
                    let (cc, conf) = j.choice_of(&ans, "color");
                    let mut mood = None;
                    if let Some(cc) = cc.as_deref().filter(|cc| {
                        cc.starts_with("mix:") && object(&q["color"]["criteria"]).contains_key(*cc)
                    }) {
                        mood = Some(cc[4..].to_owned());
                    } else {
                        if !q["mood"].is_null() {
                            mood = j.choice_of(&ans, "mood").0;
                        }
                        if let Some(cc) =
                            cc.filter(|cc| object(&q["color"]["criteria"]).contains_key(cc))
                        {
                            r["color"] = json!(cc);
                            r["color_how"] = json!("jev");
                            r["color_confidence"] = json!(round3(conf));
                        }
                    }
                    if let Some(m) = mood.filter(|m| MOODS.iter().any(|(key, _)| key == m)) {
                        let (ids, err) = pick_mix(j, &state, &m, &c_opts, text, 3);
                        if !truth(&r["color"]) {
                            r["color"] = json!(ids.first().ok_or_else(|| anyhow::anyhow!(
                                "IndexError: list index out of range"
                            ))?);
                            r["color_how"] = json!(if err.is_some() { "jev-mood" } else { "jev" });
                            r["color_confidence"] = json!(round3(conf));
                        }
                        r["color_suggestions"]=json!(ids.iter().filter(|id|r["color"]!=id.as_str()).map(|id|json!({"id":id,"name":colors[id]["name"],"colors":colors[id]["colors"]})).collect::<Vec<_>>());
                        if let Some(err) = err {
                            r["jev_error"] =
                                json!(format!("{} {err}", strv(&r["jev_error"])).trim());
                        }
                    }
                }
                if !q["title"].is_null() || !q["body"].is_null() {
                    let (tf, tc) = if !q["title"].is_null() {
                        j.choice_of(&ans, "title")
                    } else {
                        (title_font.as_deref().map(str::to_owned), 1.0)
                    };
                    let (bf, bc) = if !q["body"].is_null() {
                        j.choice_of(&ans, "body")
                    } else {
                        (body_font.as_deref().map(str::to_owned), 1.0)
                    };
                    if let (Some(tf), Some(bf)) = (
                        tf.filter(|f| object(&fonts).contains_key(f)),
                        bf.filter(|f| object(&fonts).contains_key(f)),
                    ) {
                        r["title_font"] = json!(tf);
                        r["body_font"] = json!(bf);
                        r["font_how"] = json!("jev");
                        r["title_font_confidence"] = json!(round3(tc));
                        r["body_font_confidence"] = json!(round3(bc));
                    }
                }
                Ok(())
            })();
            if let Err(e) = result {
                r["jev_error"] = json!(format!(
                    "{} color/fonts: {}",
                    strv(&r["jev_error"]),
                    error(&e, 160)
                ));
            }
        }
    }
    if !truth(&r["color"]) {
        r["color"] = json!(color.as_deref().unwrap_or("template"));
        r["color_how"] = json!(if color.as_deref().is_some() {
            "user"
        } else {
            "default"
        });
    }
    if !truth(&r["title_font"]) {
        r["title_font"] = json!(title_font.as_deref().unwrap_or("pretendard"));
        r["body_font"] = json!(body_font.as_deref().unwrap_or("pretendard"));
        r["font_how"] = json!(
            if title_font.as_deref().is_some() && body_font.as_deref().is_some() {
                "user"
            } else {
                "default"
            }
        );
    }
    if color.as_deref().is_some() && matches!(strv(&r["color_how"]), "jev" | "jev-mood") {
        r["color_how"] = json!("user");
    }
    r["template_name"] = tpl["name"].clone();
    r["scheme"] = tpl["scheme"].clone();
    r["house"] = tpl["house"].clone();
    if r["color"] != "template" {
        r["color_name"] = colors[strv(&r["color"])]["name"].clone();
    }
    Ok(r)
}
pub fn command(args: &[String]) -> Result<()> {
    let pos = crate::positional(args);
    let text = read_arg(
        pos.first()
            .copied()
            .unwrap_or_else(|| crate::opt(args, "--brief").unwrap_or("")),
    )?;
    if py_trim(&text).is_empty() {
        bail!("브리프가 비었습니다 — 파일·문장·- (stdin)");
    }
    let opts = PickOptions {
        scheme: crate::opt(args, "--scheme"),
        template: crate::opt(args, "--template"),
        exclude: crate::opt(args, "--exclude")
            .unwrap_or("")
            .split(',')
            .filter(|s| !s.is_empty())
            .collect(),
        title_font: crate::opt(args, "--title-font"),
        body_font: crate::opt(args, "--body-font"),
        color: crate::opt(args, "--color"),
        n: crate::opt(args, "--n")
            .unwrap_or("3")
            .parse::<isize>()?
            .max(1) as usize,
        series: crate::opt(args, "--series"),
        history: crate::opt(args, "--history"),
        synopsis: crate::opt(args, "--synopsis"),
    };
    let r = pick_result(
        &text,
        opts,
        (!has(args, "--no-jev")).then_some(&RealJev as &dyn Jev),
    )?;
    if has(args, "--json") {
        println!("{}", crate::dump(&r, true));
        return Ok(());
    }
    let fonts = crate::fonts()?;
    if truth(&r["synopsis"]) {
        println!(
            "시놉시스 전략: {} — 템플릿 고르기에 반영",
            strv(&r["synopsis"])
        );
    }
    let conf = if !r["template_confidence"].is_null() {
        format!(" 확신 {}", display(&r["template_confidence"]))
    } else {
        String::new()
    };
    println!(
        "템플릿: {} ({}, {}) — 경로 {}{conf}",
        strv(&r["template"]),
        strv(&r["template_name"]),
        strv(&r["scheme"]),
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
    let cname = if r["color"] == "template" {
        "템플릿 원래 색".into()
    } else {
        format!("{} ({})", strv(&r["color"]), display(&r["color_name"]))
    };
    let conf = if !r["color_confidence"].is_null() {
        format!(" 확신 {}", display(&r["color_confidence"]))
    } else {
        String::new()
    };
    println!("색 체계: {cname} — 경로 {}{conf}", strv(&r["color_how"]));
    if !array(&r["color_suggestions"]).is_empty() {
        println!(
            "어울리는 색 조합(--color): {}",
            array(&r["color_suggestions"])
                .iter()
                .map(|s| format!(
                    "{} {} {}",
                    strv(&s["id"]),
                    strv(&s["name"]),
                    join(&s["colors"], " ")
                ))
                .collect::<Vec<_>>()
                .join(" / ")
        );
    }
    println!(
        "서체: 제목 {} · 본문 {} — 경로 {}",
        strv(&fonts[strv(&r["title_font"])]["name"]),
        strv(&fonts[strv(&r["body_font"])]["name"]),
        strv(&r["font_how"])
    );
    if truth(&r["jev_error"]) {
        eprintln!("Jev 실패로 기본값 사용: {}", strv(&r["jev_error"]));
    }
    println!(
        "다음: meta-slide new <덱폴더> --template {} --color {} --title-font {} --body-font {}{}",
        strv(&r["template"]),
        strv(&r["color"]),
        strv(&r["title_font"]),
        strv(&r["body_font"]),
        if truth(&r["synopsis"]) {
            format!(" --synopsis {}", strv(&r["synopsis"]))
        } else {
            String::new()
        }
    );
    Ok(())
}
