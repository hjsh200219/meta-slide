use super::*;

const OUTLINE: &str = "---\ntitle: 시험 덱\npresenter: 발표자 · 의도\n---\n# 첫 장\n## 첫 헤드라인은 결론 문장이다\n- 근거 하나\n- 근거 둘\n## 두 번째 장 {diagram}\n- a\n- b\n- c\n- d\n- e\n- f\n| 표 | 값 |\n| a | 1 |\n# 끝\n## 오늘 드린 말씀 {summary}\n- 요약\n";
fn codes(issues: &[Value]) -> Vec<&str> {
    issues.iter().map(|i| strv(&i["code"])).collect()
}
#[test]
fn parse_and_checks() {
    let (m, s, l) = parse_outline(OUTLINE);
    assert_eq!(m["title"], "시험 덱");
    assert_eq!(s, json!(["첫 장", "끝"]));
    assert_eq!(
        l.iter().map(|v| v["tag"].clone()).collect::<Vec<_>>(),
        vec![Value::Null, json!("diagram"), json!("summary")]
    );
    let issues = check_outline(&m, &s, &l, None);
    let c = codes(&issues);
    assert!(c.contains(&"too-many-points"));
    assert!(c.contains(&"table"));
    assert!(!c.contains(&"no-summary"));
}
#[test]
fn no_summary_warns() {
    let (m, s, l) = parse_outline("---\ntitle: t\n---\n## 하나\n- a\n");
    assert!(codes(&check_outline(&m, &s, &l, None)).contains(&"no-summary"));
}
#[test]
fn layout_fallback() {
    let (_, _, s) = parse_outline("## a {table}\n## b {summary}\n");
    let m = map_layouts(
        &s,
        &json!({"layouts":[{"i":0,"layout":"cover","label":"c"},{"i":1,"layout":"points","label":"p"}]}),
        None,
    );
    assert_eq!(m[0]["use"], "points");
    assert_eq!(m[1]["use"], "points");
}
#[test]
fn layout_missing_is_none() {
    let (_, _, s) = parse_outline("## a {quote}\n");
    let m = map_layouts(
        &s,
        &json!({"layouts":[{"i":0,"layout":"cover","label":"c"},{"i":1,"layout":"compare","label":"v"}]}),
        None,
    );
    assert!(m[0]["use"].is_null());
}
#[test]
fn sentence_headline() {
    let (m, s, l) = parse_outline(
        "---\ntitle: t\npresenter: p\n---\n# a\n## 결품률이 절반이 됐다\n## 결품률 절반으로 감소\n## 고유 기능 9개\n## 연장을 요청합니다\n## “세상을 바꾸자는 겁니다” {quote}\n## 「그래도 내 눈으로 봐야 안심된다」\n## 여러분의 80%가 고른 답 「줄었다」\n## 반론 「자율이 낫다」는 틀렸다\n",
    );
    let hit = check_outline(&m, &s, &l, None)
        .iter()
        .filter(|i| i["code"] == "sentence-headline")
        .map(|i| i["slide"].clone())
        .collect::<Vec<_>>();
    assert_eq!(hit, vec![json!(1), json!(4), json!(8)]);
}
#[test]
fn script_excerpt_keeps_tail() {
    let t = format!("{}요청", "가".repeat(9000));
    let x = script_excerpt(&t, 6000);
    assert!(x.ends_with("요청"));
    assert!(x.chars().count() <= 6020);
}
#[test]
fn archive_fields() {
    let syns = crate::synopses().unwrap();
    assert!(object(&syns).len() >= 40);
    let layouts = crate::layouts();
    for (k, s) in object(&syns) {
        for f in [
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
        ] {
            assert!(s.get(f).is_some(), "{k}.{f}");
        }
        assert_eq!(k, strv(&s["slug"]));
        assert!(!synopsis::synopsis_desc(s).contains("p8"));
        let mut ids = std::collections::HashSet::new();
        for b in array(&s["beats"]) {
            assert!(ids.insert(strv(&b["id"])));
            assert!(object(&layouts).contains_key(strv(&b["layout"])));
        }
        assert!(array(&s["beats"]).iter().any(|b| truth(&b["required"])));
        for l in array(&s["layout_prefer"]) {
            assert!(object(&layouts).contains_key(strv(l)));
        }
        assert!(matches!(
            strv(&syn_knobs(Some(s))["summary"]),
            "front" | "end" | "none"
        ));
    }
}
#[test]
fn examples_pass_own_checks() {
    let syns = crate::synopses().unwrap();
    for (k, s) in object(&syns) {
        let (m, sec, sl) = parse_outline(strv(&s["example"]));
        assert_eq!(m["synopsis"], *k);
        let warns = check_outline(&m, &sec, &sl, Some(s))
            .into_iter()
            .filter(|i| i["level"] != "info")
            .collect::<Vec<_>>();
        assert!(warns.is_empty(), "{k}: {warns:?}");
    }
}
#[test]
fn knobs_change_checks() {
    let syns = crate::synopses().unwrap();
    let (m, s, l) = parse_outline(OUTLINE);
    let base = check_outline(&m, &s, &l, None);
    let apple = check_outline(&m, &s, &l, Some(&syns["apple-keynote"]));
    let bluf = check_outline(&m, &s, &l, Some(&syns["bluf-report"]));
    assert_eq!(
        codes(&base)
            .iter()
            .filter(|c| **c == "too-many-points")
            .count(),
        1
    );
    assert_eq!(
        codes(&apple)
            .iter()
            .filter(|c| **c == "too-many-points")
            .count(),
        2
    );
    assert!(codes(&apple).contains(&"few-images"));
    assert!(!codes(&bluf).contains(&"no-front-summary"));
    let (m, s, l) = parse_outline(
        "# 가\n## 하나 {points}\n## 둘 {chart}\n## 셋 {chart}\n## 넷 {points}\n## 끝으로 정리 {summary}\n",
    );
    assert!(
        codes(&check_outline(&m, &s, &l, Some(&syns["bluf-report"]))).contains(&"no-front-summary")
    );
    assert!(!codes(&check_outline(&m, &s, &l, None)).contains(&"no-summary"));
}
#[test]
fn pick_order_without_jev() {
    let r = pick_synopsis("아무 원고", None, false, None, None, 3).unwrap();
    assert_eq!(r["synopsis"], "bluf-report");
    assert_eq!(r["how"], "default");
    let r = pick_synopsis(
        "---\nsynopsis: ted-big-idea\n---\n# a\n## b",
        None,
        false,
        None,
        None,
        3,
    )
    .unwrap();
    assert_eq!(r["synopsis"], "ted-big-idea");
    assert_eq!(r["how"], "outline");
    let r = pick_synopsis(
        "---\nsynopsis: ted-big-idea\n---\n",
        Some("vc-pitch"),
        false,
        None,
        None,
        3,
    )
    .unwrap();
    assert_eq!(r["how"], "user");
    assert!(pick_synopsis("x", Some("없는-전략"), false, None, None, 3).is_err());
}
#[test]
fn skeleton_roundtrip() {
    let syns = crate::synopses().unwrap();
    let s = &syns["consulting-pyramid"];
    let (m, sec, sl) = parse_outline(&synopsis_skeleton(s, &json!({"title":"제목"})));
    assert_eq!(m["synopsis"], "consulting-pyramid");
    assert_eq!(
        sl.iter().map(|s| s["tag"].clone()).collect::<Vec<_>>(),
        array(&s["beats"])
            .iter()
            .map(|b| b["layout"].clone())
            .collect::<Vec<_>>()
    );
    let mut sections = Vec::new();
    for b in array(&s["beats"]) {
        if !sections.contains(&b["section"]) {
            sections.push(b["section"].clone());
        }
    }
    assert_eq!(sec, json!(sections));
}
#[test]
fn beats_missing_and_order() {
    let syns = crate::synopses().unwrap();
    let j = json!([{"n":1,"beat":"hook","beat_confidence":0.9},{"n":2,"beat":"three","beat_confidence":0.9},{"n":3,"beat":"villain","beat_confidence":0.9},{"n":4,"beat":"reveal","beat_confidence":0.2}]);
    let issues = beat_issues(&syns["apple-keynote"], array(&j));
    assert!(codes(&issues).contains(&"beat-order"));
    assert!(
        strv(&issues.iter().find(|i| i["code"] == "beat-missing").unwrap()["msg"]).contains("공개")
    );
}
#[test]
fn colors_load_and_filter() {
    let cs = crate::deck::colors().unwrap();
    assert!(object(&cs).len() >= 150);
    let opts = picking::color_options(&json!({"scheme":"dark"})).unwrap();
    assert!(!object(&opts).is_empty());
    assert!(object(&opts).values().all(|c| c["scheme"] == "dark"));
}
#[derive(Default)]
struct FakeJev {
    first: String,
    fail_second: bool,
    asked: std::sync::Mutex<Vec<Value>>,
}
impl Jev for FakeJev {
    fn ask(&self, _state: &Value, q: &Value, _timeout: u64) -> Result<Value> {
        self.asked.lock().unwrap().push(q.clone());
        if !q["mix"].is_null() {
            if self.fail_second {
                bail!("RuntimeError: 시험용 실패");
            }
            let ks = object(&q["mix"]["criteria"]).keys().collect::<Vec<_>>();
            let mut p = json!({});
            p[ks[0]] = json!(0.2);
            p[ks[1]] = json!(0.3);
            p[ks[2]] = json!(0.5);
            return Ok(
                json!({"mix":{"type":"choice","choice":ks[2],"confidence":0.5,"probabilities":p}}),
            );
        }
        Ok(Value::Object(object(q).iter().map(|(k,v)|(k.clone(),json!({"type":"choice","choice":if k=="color"{self.first.clone()}else if k=="mood"{"deep".to_owned()}else{object(&v["criteria"]).keys().next().unwrap().clone()},"confidence":0.9}))).collect()))
    }
}
fn fake_pick(first: &str, fail_second: bool) -> (Value, FakeJev) {
    let fake = FakeJev {
        first: first.into(),
        fail_second,
        ..Default::default()
    };
    let opts = picking::PickOptions {
        template: Some("broadside"),
        n: 3,
        ..Default::default()
    };
    let r = picking::pick_result("신약 임상 결과 투자 설명", opts, Some(&fake)).unwrap();
    (r, fake)
}
#[test]
fn jev_sees_moods_first_then_distinct_mixes() {
    let (r, fake) = fake_pick("mix:blue", false);
    let q = fake.asked.lock().unwrap();
    let first = &q[0]["color"]["criteria"];
    assert!(object(first).len() <= 250);
    assert!(object(first).contains_key("template"));
    assert!(object(first).contains_key("mix:blue"));
    assert!(!object(first).keys().any(|k| k.starts_with("mix-")));
    let second = &q[1]["mix"]["criteria"];
    let names = object(second)
        .values()
        .map(strv)
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(names.len(), object(second).len());
    assert!(strv(&r["color"]).starts_with("mix-blue-"));
    assert_eq!(r["color_how"], "jev");
    assert!(r["jev_error"].is_null());
    assert_eq!(fake_pick("mix:blue", false).0["color"], r["color"]);
}
#[test]
fn second_question_failure_keeps_mood() {
    let (r, _) = fake_pick("mix:deep", true);
    assert!(strv(&r["color"]).starts_with("mix-deep-"));
    assert_eq!(r["color_how"], "jev-mood");
    assert!(strv(&r["jev_error"]).contains("시험용 실패"));
}
#[test]
fn keep_or_system_still_suggests_three_mixes() {
    for first in ["template", "fintech-crypto"] {
        let (r, fake) = fake_pick(first, false);
        assert_eq!(r["color"], first);
        assert_eq!(r["color_how"], "jev");
        assert_eq!(fake.asked.lock().unwrap().len(), 2);
        let sug = array(&r["color_suggestions"]);
        assert_eq!(sug.len(), 3);
        assert_eq!(
            sug.iter()
                .map(|s| strv(&s["id"]))
                .collect::<std::collections::HashSet<_>>()
                .len(),
            3
        );
        assert!(
            sug.iter()
                .all(|s| strv(&s["id"]).starts_with("mix-deep-") && truth(&s["name"]))
        );
    }
}
#[test]
fn no_question_when_color_given() {
    let fake = FakeJev {
        first: "x".into(),
        ..Default::default()
    };
    let opts = picking::PickOptions {
        template: Some("broadside"),
        color: Some("mix-blue-001"),
        n: 3,
        ..Default::default()
    };
    let r = picking::pick_result("글", opts, Some(&fake)).unwrap();
    assert_eq!(r["color"], "mix-blue-001");
    assert_eq!(r["color_how"], "user");
    assert_eq!(fake.asked.lock().unwrap().len(), 1);
    assert!(fake.asked.lock().unwrap()[0].get("color").is_none());
}
struct TraceJev {
    first: String,
    fail: bool,
    asked: std::sync::Mutex<Vec<Value>>,
}
impl Jev for TraceJev {
    fn ask(&self, state: &Value, q: &Value, timeout: u64) -> Result<Value> {
        self.asked
            .lock()
            .unwrap()
            .push(json!({"state":state,"questions":q,"timeout":timeout}));
        if !q["mix"].is_null() {
            if self.fail {
                bail!("RuntimeError: 시험용 실패");
            }
            let ks = object(&q["mix"]["criteria"]).keys().collect::<Vec<_>>();
            let mut p = json!({});
            p[ks[0]] = json!(0.2);
            p[ks[1]] = json!(0.3);
            p[ks[2]] = json!(0.5);
            return Ok(
                json!({"mix":{"type":"choice","choice":ks[2],"confidence":0.5,"probabilities":p}}),
            );
        }
        let mut ans = json!({});
        for (k, v) in object(q) {
            if v["type"] == "noul" {
                ans[k] = json!({"type":"noul","noul":0.8});
            } else {
                let ks = object(&v["criteria"]).keys().collect::<Vec<_>>();
                let mut p = json!({});
                p[ks[0]] = json!(0.9);
                if ks.len() > 1 {
                    p[ks[1]] = json!(0.1);
                }
                ans[k] = json!({"type":"choice","choice":if k=="color"{self.first.as_str()}else if k=="mood"{"deep"}else{ks[0]},"confidence":0.9,"probabilities":p});
            }
        }
        Ok(ans)
    }
}
fn normalized(mut v: Value) -> Value {
    match &mut v {
        Value::String(s) => {
            *s = s.replace("slide.py synopsis", "meta-slide synopsis");
        }
        Value::Array(a) => {
            for x in a {
                *x = normalized(x.take());
            }
        }
        Value::Object(o) => {
            for x in o.values_mut() {
                *x = normalized(x.take());
            }
        }
        _ => {}
    }
    v
}
#[test]
fn jev_requests_and_results_match_baseline() {
    let cases: Value = serde_json::from_str(include_str!("fixtures/jev-contracts.json")).unwrap();
    for (i, c) in array(&cases).iter().enumerate() {
        let j = TraceJev {
            first: strv(&c["first"]).into(),
            fail: truth(&c["fail"]),
            asked: Default::default(),
        };
        let result = match strv(&c["kind"]) {
            "pick" => picking::pick_result(
                "신약 임상 결과 투자 설명",
                picking::PickOptions {
                    template: c["options"]["template_id"].as_str(),
                    color: c["options"]["color"].as_str(),
                    n: 3,
                    ..Default::default()
                },
                Some(&j),
            )
            .unwrap(),
            "synopsis" => synopsis::pick_synopsis_with(
                "신약 임상 결과 투자 설명",
                None,
                Some(&j),
                None,
                None,
                3,
            )
            .unwrap(),
            "outline" => {
                let (m, _, slides) = parse_outline(strv(&c["text"]));
                let syns = crate::synopses().unwrap();
                let templates = crate::templates().unwrap();
                json!(
                    judging::slide_checks(
                        &slides,
                        &m,
                        Some(&templates["broadside"]),
                        c["synopsis"].as_str().map(|k| &syns[k]),
                        &j
                    )
                    .unwrap()
                )
            }
            _ => panic!(),
        };
        assert_eq!(
            normalized(result),
            normalized(c["result"].clone()),
            "case {i} result"
        );
        let mut got = j.asked.into_inner().unwrap();
        let mut expected = array(&c["asked"]).to_vec();
        let order = |v: &Value| crate::dump(v, false);
        got.sort_by_key(order);
        expected.sort_by_key(order);
        assert_eq!(json!(got), json!(expected), "case {i} requests");
    }
}
#[test]
fn python_unicode_rules_match_baseline() {
    let cases: Value =
        serde_json::from_str(include_str!("fixtures/unicode-outlines.json")).unwrap();
    for (i, c) in array(&cases).iter().enumerate() {
        let (m, s, l) = parse_outline(strv(&c["text"]));
        assert_eq!(m, c["meta"], "case {i} meta");
        assert_eq!(s, c["sections"], "case {i} sections");
        assert_eq!(json!(l), c["slides"], "case {i} slides");
        assert_eq!(
            json!(check_outline(&m, &s, &l, None)),
            c["issues"],
            "case {i} issues"
        );
    }
}
#[test]
fn same_gate_for_auto_pick() {
    for scheme in ["light", "dark"] {
        let options = picking::color_options(&json!({"scheme":scheme})).unwrap();
        let mixes = object(&options)
            .values()
            .filter(|c| truth(&c["mood"]))
            .collect::<Vec<_>>();
        let (expected_mixes, expected_systems) = if scheme == "light" {
            (52, 96)
        } else {
            (213, 20)
        };
        assert_eq!(mixes.len(), expected_mixes, "{scheme}");
        assert_eq!(object(&options).len() - mixes.len(), expected_systems);
        assert!(mixes.iter().all(|c| c["scheme"] == scheme
            && crate::deck::contrast(strv(&c["fg"]), strv(&c["bg"])) >= 7.0));
    }
}
#[test]
fn python_confidence_rounding() {
    let cases: Value = serde_json::from_str(include_str!("fixtures/rounding.json")).unwrap();
    for c in array(&cases) {
        assert_eq!(
            round3(number(&c["value"])),
            number(&c["rounded"]),
            "{}",
            c["value"]
        );
    }
}

#[test]
fn review_report_periods() {
    for (label, warning) in [
        ("작년 4분기 12건, 올해 4분기 18건", true),
        ("2025.4Q 12건, 2026.4Q 18건 (12월 23일 기준)", false),
        ("올해의 목표", false),
    ] {
        let (m, s, l) = parse_outline(&format!("## 실적 비교\n- {label}\n"));
        assert_eq!(
            codes(&check_outline(&m, &s, &l, None)).contains(&"relative-period"),
            warning
        );
    }
}
#[test]
fn review_palette() {
    let all = crate::deck::colors().unwrap();
    assert!(object(&all).contains_key("mix-blue-003"));
    let opts = picking::color_options(&json!({})).unwrap();
    assert!(!object(&opts).contains_key("mix-blue-003"));
    assert_eq!(
        object(&opts).values().filter(|c| truth(&c["pick"])).count(),
        31
    );
    let mut seen = std::collections::HashSet::new();
    for (id, c) in object(&opts) {
        assert!(
            seen.insert(["bg", "fg", "primary", "secondary", "accent"].map(|r| strv(&c[r]))),
            "{id}"
        );
        assert!(
            crate::deck::contrast(strv(&c["bg"]), strv(&c["accent"])) >= 3.,
            "{id}"
        );
    }
}

#[test]
fn automatic_color_must_have_been_offered() {
    for excluded in ["financial-dashboard", "mix-blue-003"] {
        let (result, fake) = fake_pick(excluded, false);
        let questions = fake.asked.lock().unwrap();
        assert!(!object(&questions[0]["color"]["criteria"]).contains_key(excluded));
        assert_ne!(result["color"], excluded);
        assert!(strv(&result["color"]).starts_with("mix-deep-"));
    }
}
