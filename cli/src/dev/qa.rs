use super::*;
use crate::deck::saturation;
use crate::shots::cdp::Browser;
use sha1::{Digest, Sha1};
fn selected(args: &[String]) -> Result<Vec<(String, Value)>> {
    let ts = crate::templates()?;
    let only = only(args);
    Ok(ts
        .as_object()
        .context("템플릿 목록")?
        .iter()
        .filter(|(k, _)| only.is_empty() || only.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect())
}
fn workers(args: &[String], default: usize) -> Result<usize> {
    let count = crate::opt(args, "--workers")
        .map(str::parse::<usize>)
        .transpose()?
        .unwrap_or(default);
    if count == 0 {
        bail!("max_workers must be greater than 0")
    }
    Ok(count)
}
fn jobs<T: Send, R: Send, F: Fn(T) -> R + Sync>(items: Vec<T>, count: usize, f: F) -> Vec<R> {
    let pending = std::sync::Mutex::new(items.into_iter().enumerate());
    let done = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..count {
            let (pending, done, f) = (&pending, &done, &f);
            scope.spawn(move || {
                loop {
                    let next = pending.lock().unwrap().next();
                    let Some((i, item)) = next else { break };
                    let result = f(item);
                    done.lock().unwrap().push((i, result));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, r)| r).collect()
}
fn classify(t: &Value, slides: &[Value]) -> Result<BTreeMap<usize, (Option<String>, f64)>> {
    classify_with(t, slides, meta_common::jev::ask)
}
fn classify_with(
    t: &Value,
    slides: &[Value],
    ask: impl Fn(&Value, &Value, u64) -> Result<Value>,
) -> Result<BTreeMap<usize, (Option<String>, f64)>> {
    let mut questions = serde_json::Map::new();
    for s in slides {
        let i = s["i"].as_u64().context("장 번호")?;
        let instr = format!(
            "슬라이드 덱 「{}」의 {}번째 장이다(전체 {}장). 장 이름표와 글로 보아 이 장의 레이아웃 종류를 하나 고른다. 첫 장은 대개 표지, 마지막 장은 대개 마무리다.",
            t["name"].as_str().unwrap_or(""),
            i + 1,
            slides.len()
        );
        questions.insert(
            format!("s{i}"),
            meta_common::jev::choice(&instr, crate::layouts()),
        );
    }
    let state = json!({"deck":t["name"],"slides":slides.iter().map(|s|json!({"n":s["i"].as_u64().unwrap()+1,"label":s["label"],"text":s["text"].as_str().unwrap_or("").chars().take(500).collect::<String>()})).collect::<Vec<_>>()});
    let entries: Vec<_> = questions.into_iter().collect();
    let mut out = BTreeMap::new();
    for chunk in entries.chunks(20) {
        let part: serde_json::Map<_, _> = chunk.iter().cloned().collect();
        let ans = ask(&state, &Value::Object(part.clone()), 120)?;
        for k in part.keys() {
            let (c, conf) = meta_common::jev::choice_of(&ans, k);
            out.insert(k[1..].parse()?, (c, crate::round(conf, 3)));
        }
    }
    Ok(out)
}
pub(super) fn index(args: &[String]) -> Result<()> {
    let force = args.iter().any(|s| s == "--force");
    let only = only(args);
    let dst = crate::data().join("index.json");
    let mut idx = if !force && dst.is_file() {
        read_json(&dst)?
    } else {
        json!({})
    };
    let mut todo = vec![];
    {
        let mut b = Browser::launch(1920, 1080)?;
        for (slug, t) in selected(args)? {
            let html = Path::new(t["dir"].as_str().context("템플릿 폴더")?).join("template.html");
            let hash = format!("{:x}", Sha1::digest(fs::read(&html)?))[..12].to_owned();
            if !force && only.is_empty() && idx[&slug]["hash"].as_str() == Some(&hash) {
                continue;
            }
            b.navigate(&html)?;
            thread::sleep(Duration::from_millis(400));
            let ss = b
                .evaluate(constants::SLIDES_JS)?
                .as_array()
                .context("장 목록")?
                .clone();
            todo.push((slug, t, hash, ss));
        }
    }
    for (slug, result) in jobs(todo, 4, |(slug, t, hash, ss)| {
        let result = (|| -> Result<Value> {
            let got = classify(&t, &ss)?;
            let lay=ss.iter().map(|s|{let i=s["i"].as_u64().unwrap()as usize;let(c,conf)=got.get(&i).cloned().unwrap_or((None,0.0));json!({"i":i,"label":s["label"],"layout":c.unwrap_or("points".into()),"conf":conf,"text":s["text"].as_str().unwrap_or("").chars().take(160).collect::<String>()})}).collect::<Vec<_>>();
            let accents = t["palette"]
                .as_object()
                .map(|p| {
                    p.values()
                        .filter_map(Value::as_str)
                        .filter(|v| v.starts_with('#') && v.len() == 7 && saturation(v) > 0.35)
                        .count()
                })
                .unwrap_or(0);
            Ok(json!({"hash":hash,"layouts":lay,"accents":accents,"slide_total":ss.len()}))
        })();
        (slug, result)
    }) {
        match result {
            Err(e) => eprintln!(
                "  실패 {slug}: JevError: {}",
                e.to_string().chars().take(160).collect::<String>()
            ),
            Ok(row) => {
                let kinds: BTreeSet<_> = row["layouts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(|v| v["layout"].as_str())
                    .collect();
                println!(
                    "  {slug}: {}장 · 포인트 색 {} · {}",
                    row["slide_total"],
                    row["accents"],
                    kinds.into_iter().collect::<Vec<_>>().join(", ")
                );
                idx[&slug] = row;
            }
        }
    }
    idx = order(idx);
    write(&dst, &pretty(&idx))?;
    println!(
        "색인 {}종 → {}",
        idx.as_object().unwrap().len(),
        dst.display()
    );
    Ok(())
}
pub(super) fn thumbs(args: &[String]) -> Result<()> {
    let workers = workers(args, 6)?;
    let out = crate::data().join("thumbs");
    fs::create_dir_all(&out)?;
    let explicit = !only(args).is_empty();
    let force = args.iter().any(|s| s == "--force");
    let items: Vec<_> = selected(args)?
        .into_iter()
        .filter(|(s, _)| force || explicit || !out.join(format!("{s}.jpg")).is_file())
        .collect();
    let count = items.len();
    let results = jobs(items, workers, |(slug, t)| {
        let dest = out.join(format!("{slug}.jpg"));
        let result = (|| -> Result<()> {
            let mut b = Browser::launch(1920, 1080)?;
            b.navigate(
                &Path::new(t["dir"].as_str().context("템플릿 폴더")?).join("template.html"),
            )?;
            b.evaluate("document.fonts.ready.then(() => true)")?;
            thread::sleep(Duration::from_millis(900));
            b.evaluate(include_str!("../shots/finish_anim_js.js"))?;
            b.evaluate(include_str!("../shots/hide_ui_js.js"))?;
            let png = b.screenshot_png()?;
            let image = image::load_from_memory(&png)?.to_rgb8();
            let image = crate::shots::resize_lanczos(&image, 480, 270);
            let mut file = fs::File::create(dest)?;
            let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 78);
            encoder.encode_image(&image)?;
            Ok(())
        })();
        (slug, result)
    });
    let mut bad = 0;
    for (slug, r) in results {
        if let Err(e) = r {
            bad += 1;
            println!(
                "{slug:36} 실패 {}",
                e.to_string().chars().take(120).collect::<String>()
            );
        }
    }
    let files: Vec<_> = fs::read_dir(&out)?.filter_map(Result::ok).collect();
    let total: u64 = files
        .iter()
        .filter(|p| p.path().extension().is_some_and(|s| s == "jpg"))
        .filter_map(|p| p.metadata().ok())
        .map(|m| m.len())
        .sum();
    println!(
        "썸네일 {}/{}장 만듦 · 전체 {}장 {:.1}MB → {}",
        count - bad,
        count,
        files.len(),
        total as f64 / 1e6,
        out.display()
    );
    if bad > 0 {
        return Err(crate::exit(1));
    }
    Ok(())
}
fn reject_link(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    let linked = {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
    };
    #[cfg(not(windows))]
    let linked = meta.is_symlink();
    anyhow::ensure!(
        !linked,
        "QA 폴더에 링크를 사용할 수 없습니다: {}",
        path.display()
    );
    Ok(())
}

fn qa_root() -> Result<PathBuf> {
    let configured = std::env::var_os("META_SLIDE_QA_DIR");
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    if let Some(custom) = configured {
        let root = crate::absolute(Path::new(&custom))?;
        builder.recursive(true).create(&root)?;
        reject_link(&root)?;
        return Ok(root);
    }
    let mut root = meta_common::server::home()?;
    anyhow::ensure!(root.is_absolute(), "홈 폴더의 절대 경로가 필요합니다");
    fs::create_dir_all(&root)?;
    for name in [".cache", "meta-slide", "qa"] {
        root.push(name);
        if let Err(e) = builder.create(&root)
            && e.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(e.into());
        }
        reject_link(&root)?;
        anyhow::ensure!(root.is_dir(), "QA 폴더가 아닙니다: {}", root.display());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
    }
    Ok(root)
}

fn check_existing_tree(path: &Path) -> Result<()> {
    reject_link(path)?;
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            check_existing_tree(&entry?.path())?;
        }
    }
    Ok(())
}

fn qa_row(slug: &str, root: &Path) -> Result<Value> {
    let dest = root.join(slug);
    let args = vec![
        dest.to_string_lossy().into_owned(),
        "--template".into(),
        slug.into(),
        "--force".into(),
    ];
    crate::deck::new_quiet(&args)?;
    let r = crate::shots::capture(
        &dest.join("deck.html"),
        Some(&dest.join("shots")),
        false,
        700,
        true,
    )?;
    let slides = r["slides"].as_array().context("캡처 장 목록")?;
    let fb: Vec<_> = slides
        .iter()
        .filter(|s| {
            s["fallback_fonts"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
        })
        .map(|s| s["n"].clone())
        .collect();
    let ov: Vec<_> = slides
        .iter()
        .filter(|s| s["issues"].as_array().is_some_and(|a| !a.is_empty()))
        .map(|s| s["n"].clone())
        .collect();
    let fonts: BTreeSet<_> = slides
        .iter()
        .filter_map(|s| s["fallback_fonts"].as_array())
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let kinds: BTreeSet<_> = slides
        .iter()
        .filter_map(|s| s["issues"].as_array())
        .flatten()
        .filter_map(|v| v["kind"].as_str())
        .collect();
    let detail:Vec<_>=slides.iter().filter(|s|s["issues"].as_array().is_some_and(|a|!a.is_empty())||s["fallback_fonts"].as_array().is_some_and(|a|!a.is_empty())).map(|s|{let mut fallback=json!({});if let Some(fs)=s["fonts_used"].as_object(){for(k,v)in fs{if s["fallback_fonts"].as_array().is_some_and(|a|a.iter().any(|x|x.as_str()==Some(k))){fallback[k]=v.clone();}}}json!({"n":s["n"],"issues":s["issues"].as_array().unwrap().iter().take(3).cloned().collect::<Vec<_>>(),"fallback":fallback})}).collect();
    let sheet = r["sheet"].as_str().map(|s| {
        Path::new(s)
            .strip_prefix(root)
            .unwrap_or(Path::new(s))
            .to_string_lossy()
            .into_owned()
    });
    Ok(
        json!({"shots":r["shots"].as_array().map(Vec::len).unwrap_or(0),"fallback_slides":fb,"fallback_fonts":fonts,"overflow_slides":ov,"overflow_kinds":kinds,"note":r["note"],"sheet":sheet,"detail":detail}),
    )
}
pub(super) fn templates(args: &[String]) -> Result<()> {
    let workers = workers(args, 4)?;
    let only = only(args);
    let slugs = if only.is_empty() {
        crate::templates()?
            .as_object()
            .context("템플릿 목록")?
            .keys()
            .cloned()
            .collect::<Vec<_>>()
    } else {
        only.into_iter().map(str::to_owned).collect()
    };
    let root = qa_root()?;
    for slug in &slugs {
        anyhow::ensure!(
            Path::new(slug).file_name() == Some(slug.as_ref()),
            "잘못된 템플릿 이름"
        );
        let dest = root.join(slug);
        if dest.try_exists()? || dest.is_symlink() {
            check_existing_tree(&dest)?;
        }
    }
    let out = crate::data().join("qa_templates.json");
    let mut res = if out.exists() {
        read_json(&out)?
    } else {
        json!({})
    };
    let count = slugs.len();
    for (slug, row) in jobs(slugs, workers, |slug| {
        let row = qa_row(&slug, &root).unwrap_or_else(
            |e| json!({"error":format!("{}",e).chars().take(200).collect::<String>()}),
        );
        (slug, row)
    }) {
        let flag = if let Some(e) = row["error"].as_str() {
            e.to_owned()
        } else if row["fallback_slides"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
        {
            format!(
                "대체서체 {} {}",
                crate::dump(&row["fallback_slides"], false),
                crate::dump(&row["fallback_fonts"], false)
            )
        } else if row["overflow_slides"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
        {
            format!("넘침 {}", crate::dump(&row["overflow_slides"], false))
        } else {
            "ok".into()
        };
        let shots = row["shots"]
            .as_u64()
            .map(|n| n.to_string())
            .unwrap_or("-".into());
        println!("{slug:36} {shots:>3}장  {flag}");
        res[&slug] = row;
    }
    res = order(res);
    write(&out, &pretty(&res))?;
    let bad = res
        .as_object()
        .unwrap()
        .values()
        .filter(|v| {
            v["error"].as_str().is_some()
                || v["fallback_slides"]
                    .as_array()
                    .is_some_and(|a| !a.is_empty())
        })
        .count();
    println!(
        "\n검사 {count}종 · 오류·대체 서체 {bad}종 → {}",
        out.display()
    );
    Ok(())
}
pub(super) fn infographics(args: &[String]) -> Result<()> {
    let dir = crate::data().join("infographics");
    let mut cat = crate::load("infographics/catalog.json")?;
    let probe = dir.join("_qa.html");
    write(
        &probe,
        "<!doctype html><meta charset=\"utf-8\"><style>:root{--ms-body:\"Pretendard\";--ms-ig-1:#2563EB;--ms-ig-2:#EA580C;--ms-ig-3:#64748B;--ms-ig-4:#334155}body{margin:0}.ms-ig{width:1600px;height:700px}</style><script src=\"infographic.min.js\"></script><script src=\"icons.js\"></script><div class=\"ms-ig\" id=\"box\"></div><script src=\"meta-slide-ig.js\"></script>",
    )?;
    let thumbs = args.iter().any(|s| s == "--thumbs");
    let tdir = dir.join("thumbs");
    if thumbs {
        fs::create_dir_all(&tdir)?;
    }
    let result = (|| -> Result<()> {
        let mut stats = json!({"ok":0,"fixed_latin":0,"error":0,"empty":0});
        let mut b = Browser::launch(1600, 700)?;
        b.navigate(&probe)?;
        let names: Vec<_> = cat
            .as_object()
            .context("인포그래픽 목록")?
            .keys()
            .cloned()
            .collect();
        let latin = regex::Regex::new("[A-Za-z]{3,}")?;
        let hangul = regex::Regex::new("[가-힣]")?;
        for name in names {
            let src = crate::ig_example(&name, &cat)?;
            let data_words: BTreeSet<_> = latin
                .find_iter(src.split_once('\n').map(|(_, s)| s).unwrap_or(""))
                .map(|m| m.as_str().to_owned())
                .collect();
            let script = format!(
                r#"() => new Promise(done => {{ const src={}; const box=document.getElementById('box');box.replaceChildren();const s=document.createElement('script');s.type='text/x-infographic';s.textContent=src;box.appendChild(s);window.metaSlideRenderInfographics();setTimeout(()=>{{const svg=box.querySelector('svg');const r=svg?svg.getBoundingClientRect():{{width:0,height:0}};const vb=svg&&svg.viewBox&&svg.viewBox.baseVal;done({{state:box.getAttribute('data-ms-ig'),w:r.width,h:r.height,text:svg?svg.textContent:'',aspect:vb&&vb.height?vb.width/vb.height:0}});}},350);}})"#,
                serde_json::to_string(&src)?
            );
            let r = b.evaluate(&script)?;
            let text = r["text"].as_str().unwrap_or("");
            let words: BTreeSet<_> = latin
                .find_iter(text)
                .map(|m| m.as_str().to_owned())
                .collect();
            let fixed: Vec<_> = words.difference(&data_words).take(6).cloned().collect();
            let v = &mut cat[&name];
            v.as_object_mut().unwrap().shift_remove("qa");
            v["aspect"] = json!(crate::round(r["aspect"].as_f64().unwrap_or(0.0), 2));
            let state = if r["state"] != "ok" {
                "error"
            } else if r["w"].as_f64().unwrap_or(0.0) < 10.0
                || r["h"].as_f64().unwrap_or(0.0) < 10.0
                || !hangul.is_match(text)
            {
                "empty"
            } else if !fixed.is_empty() {
                "fixed_latin"
            } else {
                "ok"
            };
            // The reference writes qa first and keeps an existing fixed_latin key in place.
            v["qa"] = json!(state);
            if state == "fixed_latin" {
                v["fixed_latin"] = json!(fixed);
            } else if state == "ok" {
                v.as_object_mut().unwrap().shift_remove("fixed_latin");
            }
            stats[state] = json!(stats[state].as_u64().unwrap() + 1);
            if thumbs && state == "ok" {
                use base64::Engine;
                let jpeg = b.call(
                    "Page.captureScreenshot",
                    json!({"format":"jpeg","quality":60,"captureBeyondViewport":false}),
                )?;
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(jpeg["data"].as_str().context("JPEG 캡처 결과")?)?;
                fs::write(tdir.join(format!("{name}.jpg")), bytes)?;
            }
        }
        write(&dir.join("catalog.json"), &pretty(&cat))?;
        println!(
            "{}",
            stats
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| format!("{k} {v}"))
                .collect::<Vec<_>>()
                .join(" · ")
        );
        Ok(())
    })();
    let _ = fs::remove_file(probe);
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saturation_matches_index() {
        assert_eq!(saturation("#808080"), 0.0);
        assert_eq!(saturation("#ff0000"), 1.0);
        assert_eq!(saturation("#00ffff"), 1.0);
        assert_eq!(saturation("#ffcccc"), 0.19999999999999996);
        let ts = crate::templates().unwrap();
        for (slug, t) in ts.as_object().unwrap() {
            let n = t["palette"]
                .as_object()
                .into_iter()
                .flat_map(|m| m.values())
                .filter_map(Value::as_str)
                .filter(|c| c.starts_with('#') && c.len() == 7 && saturation(c) > 0.35)
                .count();
            assert_eq!(t["accents"], n, "{slug}");
        }
    }
    #[test]
    fn job_results_keep_input_order() {
        assert_eq!(jobs(vec![4, 3, 2, 1], 3, |n| n * n), vec![16, 9, 4, 1]);
    }
    #[test]
    fn index_requests_chunk_twenty_slides_without_external_api() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let handler = std::thread::spawn(move || {
            let mut requests = vec![];
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut header = vec![];
                while !header.ends_with(b"\r\n\r\n") {
                    let mut b = [0];
                    stream.read_exact(&mut b).unwrap();
                    header.push(b[0]);
                }
                let header = String::from_utf8(header).unwrap();
                let count: usize = header
                    .lines()
                    .find_map(|line| {
                        line.to_lowercase()
                            .strip_prefix("content-length:")
                            .map(|n| n.trim().parse().unwrap())
                    })
                    .unwrap();
                let mut body = vec![0; count];
                stream.read_exact(&mut body).unwrap();
                let request: Value = serde_json::from_slice(&body).unwrap();
                let mut answers = json!({});
                for key in request["questions"].as_object().unwrap().keys() {
                    answers[key] = json!({"type":"choice","choice":"points","confidence":0.8125});
                }
                let response = json!({"answers":answers}).to_string();
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                    response.len()
                )
                .unwrap();
                requests.push(request);
            }
            requests
        });
        let slides: Vec<_> = (0..21)
            .map(|i| json!({"i":i,"label":format!("한글 {i}"),"text":"가".repeat(700)}))
            .collect();
        let actual = classify_with(
            &json!({"name":"예시 덱"}),
            &slides,
            |state, questions, timeout| {
                assert_eq!(timeout, 120);
                let mut options = meta_common::jev::AskOptions::new("synthetic-index-key", timeout);
                options.endpoint = &endpoint;
                Ok(meta_common::jev::ask_with(state, questions, &options)?.answers)
            },
        )
        .unwrap();
        assert_eq!(actual.len(), 21);
        assert!(actual.values().all(|(kind,confidence)|kind.as_deref()==Some("points")&&*confidence==0.812));
        let requests = handler.join().unwrap();
        assert_eq!(
            requests[0]["questions"]
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect::<Vec<_>>(),
            (0..20).map(|i| format!("s{i}")).collect::<Vec<_>>()
        );
        assert_eq!(
            requests[1]["questions"]
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect::<Vec<_>>(),
            vec!["s20"]
        );
        assert_eq!(requests[0]["state"]["deck"], "예시 덱");
        assert_eq!(
            requests[0]["state"]["slides"][0]["text"]
                .as_str()
                .unwrap()
                .chars()
                .count(),
            500
        );
        assert_eq!(requests[1]["state"]["slides"].as_array().unwrap().len(), 21);
        assert_eq!(requests[0]["questions"]["s0"]["criteria"], crate::layouts());
        assert_eq!(
            requests[0]["questions"]["s0"]["instructions"],
            "슬라이드 덱 「예시 덱」의 1번째 장이다(전체 21장). 장 이름표와 글로 보아 이 장의 레이아웃 종류를 하나 고른다. 첫 장은 대개 표지, 마지막 장은 대개 마무리다."
        );
    }
}
