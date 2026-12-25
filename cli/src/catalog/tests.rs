use super::*;

#[test]
fn templates_have_license_and_meta() {
    let ts = templates().unwrap();
    let items = ts.as_object().unwrap();
    assert_eq!(items.len(), 231);
    for (slug, t) in items {
        let dir = Path::new(text(&t["dir"]));
        assert!(dir.join("template.html").is_file(), "{slug}");
        if let Some((prefix, _)) = slug.split_once('-')
            && t["house"] != true
            && [
                "hp", "ns", "fe", "fs", "sw", "vc", "ve", "pa", "hd", "kd", "psg", "pm", "os",
            ]
            .contains(&prefix)
        {
            assert!(dir.join("LICENSE").is_file(), "{slug}");
        }
    }
}
#[test]
fn fonts_no_gulim_batang() {
    let fonts = fonts().unwrap();
    let fonts = fonts.as_object().unwrap();
    assert_eq!(fonts.len(), 17);
    for f in fonts.values() {
        let name = text(&f["name"]).replace("고운바탕", "");
        assert!(!name.contains("굴림") && !name.contains("바탕"), "{name}");
    }
}
#[test]
fn infographic_catalog() {
    let cat = load("infographics/catalog.json").unwrap();
    assert_eq!(cat.as_object().unwrap().len(), 276);
    let mut count = 0;
    for f in ig_families(&cat, true, None).as_object().unwrap().values() {
        let names = f["names"].as_array().unwrap();
        assert!(names.len() <= 250);
        for n in names {
            assert!(cat[text(n)].get("qa").is_none_or(|x| x == "ok"));
            assert!(ig_example(text(n), &cat).unwrap().contains(text(n)));
            count += 1;
        }
    }
    assert_eq!(count, 265);
    assert!(
        ig_example("compare-swot", &cat)
            .unwrap()
            .contains("infographic compare-swot")
    );
}
#[test]
fn ig_families_min_aspect() {
    let cat = json!({"a-tall":{"family":"a","desc":"x · 모양: t","aspect":0.8},"a-wide":{"family":"a","desc":"x · 모양: w","aspect":2.5},"b-tall":{"family":"b","desc":"y · 모양: t","aspect":0.5}});
    assert_eq!(
        ig_families(&cat, true, Some(1.3)),
        json!({"a":{"desc":"x","names":["a-wide"]}})
    );
    assert_eq!(ig_families(&cat, true, None).as_object().unwrap().len(), 2);
}
#[test]
fn diagram_catalog() {
    let cat = load("diagrams/catalog.json").unwrap();
    let antv = ig_families(&load("infographics/catalog.json").unwrap(), false, None);
    assert_eq!(cat.as_object().unwrap().len(), 10);
    let dir = data().join("diagrams");
    assert!(dir.join("LICENSE").is_file());
    for (name, d) in cat.as_object().unwrap() {
        assert!(antv.get(name).is_none());
        assert!(dir.join("examples").join(text(&d["example"])).is_file());
        assert!(!diagram_doc(d).unwrap().is_empty());
        assert_eq!(contract(d).unwrap().is_empty(), d["verify"].is_null());
        assert!(d["aspect"].as_f64().unwrap() >= 1.3);
    }
    let slope = diagram_doc(&cat["slopegraph"]).unwrap();
    assert!(slope.starts_with("### Slopegraph") && !slope.contains("### Ridgeline"));
    assert!(!diagram_doc(&cat["venn"]).unwrap().contains("## Examples"));
    assert!(contract(&cat["waterfall"]).unwrap().contains("data-role"));
}
