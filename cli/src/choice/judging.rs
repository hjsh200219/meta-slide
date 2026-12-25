use super::*;

pub(super) fn slide_checks(
    slides: &[Value],
    meta: &Value,
    template: Option<&Value>,
    syn: Option<&Value>,
    j: &dyn Jev,
) -> Result<Vec<Value>> {
    let cat = crate::load("infographics/catalog.json")?;
    let fams = crate::ig_families(&cat, true, Some(1.3));
    let dgs = crate::load("diagrams/catalog.json")?;
    let mut fam_opts = Value::Object(
        object(&fams)
            .iter()
            .map(|(k, v)| {
                (
                    k.clone(),
                    json!(format!(
                        "{} ({}종)",
                        strv(&v["desc"]),
                        array(&v["names"]).len()
                    )),
                )
            })
            .collect(),
    );
    for (k, v) in object(&dgs) {
        fam_opts[format!("draw:{k}")] = json!(format!("{} (직접 그림)", strv(&v["desc"])));
    }
    let style = template
        .map(|t| format!("{} — {}", strv(&t["name"]), strv(&t["tagline"])))
        .unwrap_or_default();
    let layouts = crate::layouts();
    let available = template.map(|t| {
        array(&t["layouts"])
            .iter()
            .map(|x| strv(&x["layout"]))
            .collect::<Vec<_>>()
    });
    let mut opts = Value::Object(
        object(&layouts)
            .iter()
            .filter(|(k, _)| {
                available
                    .as_ref()
                    .is_none_or(|avail| avail.is_empty() || avail.contains(&k.as_str()))
            })
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    );
    if object(&opts).len() < 2 {
        opts = layouts.clone();
    }
    let knobs = syn_knobs(syn);
    let mut lay_ins="이 슬라이드 내용을 가장 잘 보여 줄 장 레이아웃을 하나 고른다. 핵심이 둘 이상이면 도식, 숫자가 주인공이면 숫자·그래프, 표는 가능하면 그래프.".to_owned();
    let mut beat_opts = Value::Null;
    if let Some(s) = syn {
        let pref = array(&s["layout_prefer"])
            .iter()
            .filter_map(|l| opts.get(strv(l)))
            .map(|v| strv(v).split(" — ").next().unwrap_or(""))
            .collect::<Vec<_>>();
        if !pref.is_empty() {
            lay_ins.push_str(&format!(
                " 이 덱은 「{}」 전략이라 {} 장을 우선한다.",
                strv(&s["name_ko"]),
                pref.join(", ")
            ));
        }
        beat_opts = Value::Object(
            array(&s["beats"])
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    let l = layouts.get(strv(&b["layout"])).unwrap_or(&b["layout"]);
                    (
                        strv(&b["id"]).into(),
                        json!(format!(
                            "{}번째 단계 {} — {} (주로 {} 장{})",
                            i + 1,
                            strv(&b["name"]),
                            strv(&b["goal"]),
                            strv(l).split(" — ").next().unwrap_or(""),
                            if truth(&b["count"]) {
                                format!(", {}", strv(&b["count"]))
                            } else {
                                String::new()
                            }
                        )),
                    )
                })
                .collect(),
        );
        beat_opts["none"] = json!("어느 단계에도 해당하지 않는 장(표지·덧붙임)");
    }
    let mut head_ins="헤드라인이 「현황」「배경」 같은 주제 이름표가 아니라, 듣는 사람이 가져갈 결론·주장을 담았는가? 결론은 명사형 끝맺음(「고유 기능 9개」「처방·조제에 몰림」「연장 필요」)으로 쓰는 것이 정상이다.".to_owned();
    if let Some(s) = syn {
        head_ins.push_str(&format!(
            " 이 덱의 헤드라인 문체 규칙: {} — 이 규칙에 맞는 짧은 장면·숫자·질문 헤드라인은 예.",
            strv(&s["headline_style"])
        ));
    }
    let one = |s: &Value| -> Value {
        let mut state = json!({"deck_title":fallback(meta,"title",""),"section":strv(&s["section"]),"headline":s["headline"],"body":cut(&join(&s["body"],"\n"),1500)});
        if syn.is_some() {
            let i = uint(&s["n"]) - 1;
            state["position"] = json!(format!("{} / {}장", uint(&s["n"]), slides.len()));
            state["layout_tag"] = json!(strv(&s["tag"]));
            state["previous_headline"] = if i > 0 {
                slides[i - 1]["headline"].clone()
            } else {
                json!("(없음 — 첫 장)")
            };
            state["next_headline"] = if i + 1 < slides.len() {
                slides[i + 1]["headline"].clone()
            } else {
                json!("(없음 — 마지막 장)")
            };
            state["all_headlines"] = json!(cut(
                &slides
                    .iter()
                    .enumerate()
                    .map(|(i, s)| format!("{}. {}", i + 1, strv(&s["headline"])))
                    .collect::<Vec<_>>()
                    .join("\n"),
                1500
            ));
        }
        let mut q = json!({"one_idea":noul("이 슬라이드가 하나의 메시지(아이디어)만 전달하는가? 서로 다른 주장이 둘 이상 섞여 있으면 아니오."),"message_headline":noul(&head_ins),"layout":choice(&lay_ins,opts.clone()),"infographic":noul("이 슬라이드의 본문이 단계·순서·흐름·비교·구성 요소·계층·관계·비중·추이처럼 구조가 있는 정보라서, 글 목록 대신 인포그래픽(도식·차트)으로 보여 주면 더 빨리 이해되는가? 한 문장 주장·인용·표지·간지는 아니오."),"ig_family":choice("이 슬라이드 본문을 인포그래픽으로 그린다면 가장 맞는 형태를 하나 고른다. 본문 항목의 관계(차례·대등·대립·포함·연결·수치)로 판단한다.",fam_opts.clone())});
        if let Some(syn) = syn {
            q["beat"] = choice(
                &format!(
                    "이 슬라이드는 「{}」 시놉시스의 어느 단계에 해당하는가? 덱 전체 헤드라인 흐름에서 이 장의 위치·앞뒤 장·헤드라인과 본문의 역할로 판단한다. 같은 단계가 여러 장 이어질 수 있다.",
                    strv(&syn["name_ko"])
                ),
                beat_opts.clone(),
            );
        }
        let result = (|| -> Result<Value> {
            let a = j.ask(&state, &q, 60)?;
            let (lay, lc) = j.choice_of(&a, "layout");
            let (fam, fc) = j.choice_of(&a, "ig_family");
            let mut ig_p = j.noul_of(&a, "infographic");
            let mut out = json!({"n":s["n"],"one_idea":j.noul_of(&a,"one_idea"),"message_headline":j.noul_of(&a,"message_headline"),"layout":lay,"layout_confidence":round3(lc),"infographic":ig_p,"ig_family":fam,"ig_family_confidence":round3(fc)});
            if !beat_opts.is_null() {
                let (bt, bc) = j.choice_of(&a, "beat");
                out["beat"] = json!(bt);
                out["beat_confidence"] = json!(round3(bc));
            }
            let text_first = [
                "cover",
                "divider",
                "statement",
                "quote",
                "summary",
                "closing",
                "agenda",
                "number",
            ];
            if text_first.contains(&strv(&s["tag"]))
                || (!truth(&s["tag"])
                    && lay
                        .as_deref()
                        .is_some_and(|l| l != "number" && text_first.contains(&l)))
                || s["tag"] == "image"
            {
                ig_p = None;
                out["infographic"] = Value::Null;
            }
            if ig_p.is_some_and(|p| p >= number(&knobs["ig_min"]))
                && let Some(fam) = fam.as_deref()
            {
                if let Some(dg) = fam
                    .strip_prefix("draw:")
                    .filter(|dg| object(&dgs).contains_key(*dg))
                {
                    out["diagram"] = json!(dg);
                } else if let Some(f) = object(&fams).get(fam) {
                    let names = array(&f["names"]);
                    if names.len() == 1 {
                        out["ig"] = names[0].clone();
                    } else {
                        state["deck_style"] = json!(style);
                        let criteria = Value::Object(
                            names
                                .iter()
                                .take(250)
                                .map(|nm| (strv(nm).to_owned(), cat[strv(nm)]["desc"].clone()))
                                .collect(),
                        );
                        let a2=j.ask(&state,&json!({"v":choice("이 슬라이드 내용과 덱의 시각 스타일에 가장 어울리는 인포그래픽 모양을 하나 고른다. 항목 수·글 길이·아이콘 필요 여부와 덱의 분위기로 판단한다.",criteria)}),60)?;
                        let (v, vc) = j.choice_of(&a2, "v");
                        out["ig"] = v
                            .filter(|v| object(&cat).contains_key(v))
                            .map(Value::String)
                            .unwrap_or_else(|| names[0].clone());
                        out["ig_confidence"] = json!(round3(vc));
                    }
                }
            }
            Ok(out)
        })();
        result.unwrap_or_else(|e| json!({"n":s["n"],"error":error(&e,120)}))
    };
    // Keep at most six independent slide requests in flight and return deck order.
    let cursor = std::sync::atomic::AtomicUsize::new(0);
    let results = std::sync::Mutex::new(vec![Value::Null; slides.len()]);
    std::thread::scope(|scope| {
        for _ in 0..slides.len().min(6) {
            let one = &one;
            let cursor = &cursor;
            let results = &results;
            scope.spawn(move || {
                loop {
                    let i = cursor.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= slides.len() {
                        break;
                    }
                    let r = one(&slides[i]);
                    results.lock().unwrap()[i] = r;
                }
            });
        }
    });
    Ok(results.into_inner().unwrap())
}

pub fn command(args: &[String]) -> Result<()> {
    let pos = crate::positional(args);
    let Some(arg) = pos.first() else {
        bail!("사용: outline <개요.md> [--template id] [--jev]");
    };
    let (meta, sections, slides) = parse_outline(&read_arg(arg)?);
    let syns = crate::synopses()?;
    let syn_id = crate::opt(args, "--synopsis").or_else(|| meta["synopsis"].as_str());
    let syn = syn_id.and_then(|id| object(&syns).get(id));
    let mut issues = check_outline(&meta, &sections, &slides, syn);
    if let Some(id) = syn_id.filter(|_| syn.is_none()) {
        issues.insert(0,json!({"level":"warn","code":"unknown-synopsis","msg":format!("모르는 시놉시스 전략: {id} (meta-slide synopsis)"),"slide":null}));
    }
    let templates = crate::templates()?;
    let tpl = crate::opt(args, "--template").and_then(|id| object(&templates).get(id));
    let judged = if has(args, "--jev") {
        Some(slide_checks(&slides, &meta, tpl, syn, &RealJev)?)
    } else {
        None
    };
    if let Some(judged) = &judged {
        for j in judged {
            if truth(&j["error"]) {
                issues.push(
                    json!({"level":"info","code":"jev-error","msg":j["error"],"slide":j["n"]}),
                );
                continue;
            }
            let tag = slides
                .iter()
                .find(|s| s["n"] == j["n"])
                .map(|s| strv(&s["tag"]))
                .unwrap_or("");
            if !j["one_idea"].is_null()
                && number(&j["one_idea"]) < 0.5
                && !matches!(tag, "summary" | "agenda")
            {
                issues.push(json!({"level":"warn","code":"multi-idea","msg":format!("한 장에 메시지가 둘 이상으로 보입니다(Jev {:.2}) — 나누거나 도식화(p79·p81)",number(&j["one_idea"])),"slide":j["n"]}));
            }
            let caption = syn.is_some_and(|s| {
                number(&j["beat_confidence"]) >= 0.35
                    && array(&s["beats"]).iter().any(|b| {
                        b["id"] == j["beat"] && matches!(strv(&b["layout"]), "image" | "divider")
                    })
            });
            if !j["message_headline"].is_null() && number(&j["message_headline"]) < 0.5 && !caption
            {
                issues.push(json!({"level":"warn","code":"label-headline","msg":format!("헤드라인이 이름표처럼 보입니다(Jev {:.2}) — 결론을 명사형 구로(~개·~몰림·~필요)",number(&j["message_headline"])),"slide":j["n"]}));
            }
        }
        if let Some(syn) = syn {
            issues.extend(beat_issues(syn, judged));
        }
    }
    let mapping = tpl.map(|t| map_layouts(&slides, t, judged.as_deref()));
    if has(args, "--json") {
        println!(
            "{}",
            crate::dump(
                &json!({"meta":meta,"sections":sections,"slides":slides,"issues":issues,"jev":judged,"mapping":mapping,"synopsis":syn.map(|s|s["slug"].clone())}),
                true
            )
        );
        return Ok(());
    }
    println!(
        "■ {} — {}장 · 간지 {}개{}",
        fallback(&meta, "title", "(제목 없음)"),
        slides.len(),
        array(&sections).len(),
        syn.map(|s| format!(" · 시놉시스 {}", strv(&s["name_ko"])))
            .unwrap_or_default()
    );
    println!("\n[헤드라인만 읽기 — 이것만으로 스토리가 되면 OK (p94)]");
    let mut sec = None;
    for s in &slides {
        if sec != Some(&s["section"]) {
            sec = Some(&s["section"]);
            if truth(&s["section"]) {
                println!("  ── {}", strv(&s["section"]));
            }
        }
        println!("  {:>2}. {}", uint(&s["n"]), strv(&s["headline"]));
    }
    if let Some(mapping) = mapping.filter(|m| !m.is_empty()) {
        println!(
            "\n[장 레이아웃 → {} 의 몇 번 장을 복제할지]",
            strv(&tpl.unwrap()["slug"])
        );
        for m in mapping {
            if m["use"].is_null() {
                println!(
                    "  {:>2}. {} ← 템플릿에 없음 — 같은 어휘로 새로 그림",
                    uint(&m["n"]),
                    strv(&m["want"])
                );
            } else {
                println!(
                    "  {:>2}. {} ← 템플릿 {}번 「{}」{}",
                    uint(&m["n"]),
                    strv(&m["use"]),
                    display(&m["template_slide"]),
                    display(&m["label"]),
                    if m["want"] == m["use"] {
                        String::new()
                    } else {
                        format!(" (원함 {} → 대체)", strv(&m["want"]))
                    }
                );
            }
        }
    }
    if let Some(judged) = judged.filter(|j| !j.is_empty()) {
        if let Some(syn) = syn {
            println!("\n[시놉시스 단계 — {}]", strv(&syn["name_ko"]));
            for j in &judged {
                if truth(&j["beat"]) {
                    let name = array(&syn["beats"])
                        .iter()
                        .find(|b| b["id"] == j["beat"])
                        .map(|b| strv(&b["name"]))
                        .unwrap_or("(해당 없음)");
                    println!(
                        "  {:>2}. {name}  ({})",
                        uint(&j["n"]),
                        display(&j["beat_confidence"])
                    );
                }
            }
        }
        let igs = judged
            .iter()
            .filter(|j| truth(&j["ig"]) && !j["infographic"].is_null())
            .collect::<Vec<_>>();
        println!(
            "\n[인포그래픽 — {}장]{}",
            igs.len(),
            if igs.is_empty() {
                " 없음(글·숫자 장으로 충분)"
            } else {
                ""
            }
        );
        for j in igs {
            println!(
                "  {:>2}. {}  (인포그래픽 적합 {:.2} · 계열 {} {}) — 예시: meta-slide ig {}",
                uint(&j["n"]),
                strv(&j["ig"]),
                number(&j["infographic"]),
                display(&j["ig_family"]),
                display(&j["ig_family_confidence"]),
                strv(&j["ig"])
            );
        }
        let dgs = judged
            .iter()
            .filter(|j| truth(&j["diagram"]) && !j["infographic"].is_null())
            .collect::<Vec<_>>();
        if !dgs.is_empty() {
            println!(
                "\n[직접 그린 도식 — {}장] AntV 에 없는 계열 — 규약·배치 문법대로 인라인 SVG",
                dgs.len()
            );
            for j in dgs {
                println!(
                    "  {:>2}. {}  (인포그래픽 적합 {:.2} · 계열 확신 {}) — meta-slide diagram {}",
                    uint(&j["n"]),
                    strv(&j["diagram"]),
                    number(&j["infographic"]),
                    display(&j["ig_family_confidence"]),
                    strv(&j["diagram"])
                );
            }
        }
    }
    println!(
        "\n[점검]{}",
        if issues.is_empty() {
            " 문제 없음"
        } else {
            ""
        }
    );
    for i in issues {
        let where_ = if truth(&i["slide"]) {
            format!("{}장 ", display(&i["slide"]))
        } else {
            String::new()
        };
        println!("  {:5} {where_}{}", strv(&i["level"]), strv(&i["msg"]));
    }
    Ok(())
}
