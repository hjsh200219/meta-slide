use anyhow::{Result, bail};
use regex::{Captures, Regex};
use serde_json::{Value, json};
use std::{collections::HashMap, fs, path::Path};

fn rx(s: &str) -> Regex {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<HashMap<String, Regex>>> =
        std::sync::OnceLock::new();
    let mut cache = CACHE.get_or_init(Default::default).lock().unwrap();
    cache
        .entry(s.to_owned())
        .or_insert_with(|| Regex::new(s).expect("constant expression"))
        .clone()
}
fn st(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn rgb(h: &str) -> [f64; 3] {
    let mut h = h.trim_start_matches('#').to_owned();
    if h.len() == 3 {
        h = h.chars().flat_map(|c| [c, c]).collect();
    }
    std::array::from_fn(|i| {
        u8::from_str_radix(h.get(i * 2..i * 2 + 2).unwrap_or("00"), 16).unwrap_or(0) as f64
    })
}
fn hex(a: [f64; 3]) -> String {
    format!(
        "#{:02X}{:02X}{:02X}",
        a[0].round_ties_even() as u8,
        a[1].round_ties_even() as u8,
        a[2].round_ties_even() as u8
    )
}
fn mix(a: &str, b: &str, t: f64) -> String {
    let (a, b) = (rgb(a), rgb(b));
    hex(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
}
pub fn rel_lum(h: &str) -> f64 {
    let a = rgb(h).map(|c| {
        let c = c / 255.;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * a[0] + 0.7152 * a[1] + 0.0722 * a[2]
}
pub fn contrast(a: &str, b: &str) -> f64 {
    let (a, b) = (rel_lum(a), rel_lum(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
fn hls(h: &str) -> (f64, f64, f64) {
    let [r, g, b] = rgb(h).map(|x| x / 255.);
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let l = (mx + mn) / 2.;
    if mn == mx {
        return (0., l, 0.);
    }
    let d = mx - mn;
    let s = if l <= 0.5 {
        d / (mx + mn)
    } else {
        d / (2. - mx - mn)
    };
    let (rc, gc, bc) = ((mx - r) / d, (mx - g) / d, (mx - b) / d);
    let h = if r == mx {
        bc - gc
    } else if g == mx {
        2. + rc - bc
    } else {
        4. + gc - rc
    };
    ((h / 6.).rem_euclid(1.), l, s)
}
fn from_hls(h: f64, l: f64, s: f64) -> String {
    let l = l.clamp(0., 1.);
    let s = s.clamp(0., 1.);
    if s == 0. {
        return hex([l * 255.; 3]);
    }
    let m2 = if l <= 0.5 {
        l * (1. + s)
    } else {
        l + s - l * s
    };
    let m1 = 2. * l - m2;
    let val = |h: f64| {
        let h = h.rem_euclid(1.);
        255. * if h < 1. / 6. {
            m1 + (m2 - m1) * h * 6.
        } else if h < 0.5 {
            m2
        } else if h < 2. / 3. {
            m1 + (m2 - m1) * (2. / 3. - h) * 6.
        } else {
            m1
        }
    };
    hex([val(h + 1. / 3.), val(h), val(h - 1. / 3.)])
}
pub fn hue_word(h: &str) -> &'static str {
    let (h, l, s) = hls(h);
    if s < 0.15 || l < 0.08 || l > 0.95 {
        return if 0.15 < l && l < 0.85 {
            "무채색"
        } else if l <= 0.15 {
            "검정"
        } else {
            "흰색"
        };
    }
    for (lim, w) in [
        (15., "빨강"),
        (40., "주황"),
        (65., "노랑"),
        (160., "초록"),
        (195., "청록"),
        (240., "파랑"),
        (265., "남색"),
        (300., "보라"),
        (340., "분홍"),
        (361., "빨강"),
    ] {
        if h * 360. < lim {
            return w;
        }
    }
    "빨강"
}
fn toward(c: &str, bg: &str, need: f64) -> String {
    if contrast(c, bg) >= need {
        return c.into();
    }
    let end = if contrast("#000000", bg) >= contrast("#FFFFFF", bg) {
        "#000000"
    } else {
        "#FFFFFF"
    };
    for i in 1..=20 {
        let m = mix(c, end, i as f64 / 20.);
        if contrast(&m, bg) >= need || m == end {
            return m;
        }
    }
    end.into()
}
fn on(c: &str) -> &'static str {
    ["#FFFFFF", "#111111"]
        .into_iter()
        .find(|x| contrast(x, c) >= 4.5)
        .unwrap_or("#000000")
}
pub fn colors() -> Result<Value> {
    let mut out = crate::load("colors.json")?["systems"]
        .as_object()
        .unwrap()
        .clone();
    let d = crate::load("color_mixes.json")?;
    for m in d["mixes"].as_array().unwrap() {
        let cs = m["colors"].as_array().unwrap();
        let bg = st(&cs[0]);
        let sub = st(&cs[1]);
        let acc = st(cs.get(2).unwrap_or(&cs[1]));
        let fg = [sub, "#FFFFFF", "#111111"]
            .into_iter()
            .find(|x| contrast(x, bg) >= 7.)
            .unwrap_or_else(|| on(bg));
        let dark = rel_lum(bg) < 0.2;
        let primary = toward(acc, bg, 3.);
        let mut v = json!({"name":m["name"],"scheme":if dark{"dark"}else{"light"},"primary":primary,"on_primary":on(&primary),"secondary":sub,"on_secondary":on(sub),"accent":acc,"on_accent":on(acc),"bg":bg,"fg":fg,"card":mix(bg,"#FFFFFF",if dark{0.07}else{0.55}),"card_fg":fg,"muted":mix(bg,fg,0.08),"muted_fg":toward(&mix(fg,bg,0.35),bg,4.5),"border":mix(bg,fg,0.18),"mood":m["mood"],"words":m["words"],"colors":m["colors"],"pick":m["pick"]});
        v["notes"] = d["moods"][st(&m["mood"])].clone();
        out.insert(st(&m["id"]).into(), v);
    }
    Ok(Value::Object(out))
}
fn lit() -> Regex {
    rx(
        r"#[0-9a-fA-F]{6}\b|#[0-9a-fA-F]{3}\b|rgba?\(\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*\d{1,3}\s*(?:,\s*[\d.]+\s*)?\)",
    )
}
fn norm(s: &str) -> String {
    if s.starts_with('#') {
        return hex(rgb(s));
    }
    let nums: Vec<f64> = rx(r"[\d.]+")
        .find_iter(s)
        .filter_map(|m| m.as_str().parse::<f64>().ok())
        .collect();
    hex(std::array::from_fn(|i| nums[i].min(255.).trunc()))
}
#[derive(Clone)]
struct Roles {
    bg: String,
    fg: String,
    saturated: Vec<String>,
}
fn roles(t: &Value, text: &str) -> Option<Roles> {
    let mut pal = Vec::new();
    if let Some(p) = t["palette"].as_object() {
        for (k, v) in p {
            if rx(r"^#[0-9a-fA-F]{6}$").is_match(st(v)) {
                pal.push((k.clone(), st(v).to_uppercase()))
            }
        }
    }
    let mut freq: Vec<(String, usize)> = Vec::new();
    for m in lit().find_iter(text) {
        let c = norm(m.as_str());
        if let Some(x) = freq.iter_mut().find(|x| x.0 == c) {
            x.1 += 1
        } else {
            freq.push((c, 1))
        }
    }
    let pool: Vec<&str> = if pal.is_empty() {
        freq.iter().map(|x| x.0.as_str()).collect()
    } else {
        pal.iter().map(|x| x.1.as_str()).collect()
    };
    if pool.is_empty() {
        return None;
    }
    let bg = pal
        .iter()
        .find(|x| rx(r"(?i)^(bg|background|paper|canvas|base|void|page|cream|bone)").is_match(&x.0))
        .map(|x| x.1.as_str())
        .unwrap_or_else(|| {
            let mut b = pool[0];
            for &p in &pool[1..] {
                if if t["scheme"] == "dark" {
                    rel_lum(p) < rel_lum(b)
                } else {
                    rel_lum(p) > rel_lum(b)
                } {
                    b = p
                }
            }
            b
        });
    let fg = pal
        .iter()
        .find(|x| rx(r"(?i)^(ink|text|fg|foreground|type)").is_match(&x.0))
        .map(|x| x.1.as_str())
        .unwrap_or_else(|| {
            let mut b = pool[0];
            for &p in &pool[1..] {
                if contrast(p, bg) > contrast(b, bg) {
                    b = p
                }
            }
            b
        });
    let mut sat: Vec<_> = freq
        .iter()
        .filter(|x| {
            let (_, l, s) = hls(&x.0);
            s > 0.25 && 0.12 < l && l < 0.92
        })
        .cloned()
        .collect();
    sat.sort_by_key(|x| std::cmp::Reverse(x.1));
    Some(Roles {
        bg: bg.into(),
        fg: fg.into(),
        saturated: sat.into_iter().map(|x| x.0).collect(),
    })
}
pub fn recolor_map(t: &Value, system: &Value, text: &str) -> HashMap<String, String> {
    let Some(r) = roles(t, text) else {
        return HashMap::new();
    };
    let lb = hls(&r.bg).1;
    let lf = hls(&r.fg).1;
    let targets = [
        st(&system["primary"]),
        st(&system["accent"]),
        st(&system["secondary"]),
    ];
    let lead: Vec<_> = r.saturated.iter().take(3).collect();
    let mut out = HashMap::new();
    for m in lit().find_iter(text) {
        let c = norm(m.as_str());
        let (h, l, s) = hls(&c);
        let new = if r.saturated.contains(&c) {
            let i = lead.iter().position(|x| **x == c).unwrap_or_else(|| {
                let mut at = 0;
                let mut distance = f64::INFINITY;
                for (i, x) in lead.iter().enumerate() {
                    let d = (hls(x).0 - h).abs();
                    let d = d.min(1. - d);
                    if d < distance {
                        at = i;
                        distance = d
                    }
                }
                at
            });
            let tgt = targets[i];
            let (th, tl, ts) = hls(tgt);
            if (tl - l).abs() <= 0.22 {
                tgt.into()
            } else {
                from_hls(th, l, ts.min(s.max(0.35)))
            }
        } else {
            mix(
                st(&system["bg"]),
                st(&system["fg"]),
                ((l - lb) / if lf == lb { 1e-6 } else { lf - lb }).clamp(0., 1.),
            )
        };
        out.insert(c, new);
    }
    out
}
pub fn apply_recolor(text: &str, mapping: &HashMap<String, String>) -> String {
    lit()
        .replace_all(text, |m: &Captures| {
            let lit = &m[0];
            let Some(new) = mapping.get(&norm(lit)) else {
                return lit.into();
            };
            if lit.starts_with('#') {
                return new.clone();
            }
            let [r, g, b] = rgb(new).map(|x| x as u8);
            let nums: Vec<_> = rx(r"[\d.]+")
                .find_iter(lit)
                .map(|x| x.as_str().to_owned())
                .collect();
            if nums.len() > 3 {
                format!("rgba({r}, {g}, {b}, {})", nums[3])
            } else {
                format!("rgb({r}, {g}, {b})")
            }
        })
        .into_owned()
}
pub fn ig_on(pal: &[String], bg: Option<&str>) -> (Option<String>, Option<f64>) {
    let valid = rx(r"^#[0-9a-fA-F]{6}$");
    let Some(acc) = pal.first().filter(|x| valid.is_match(x)) else {
        return (None, None);
    };
    let on = if contrast("#FFFFFF", acc) >= contrast("#111111", acc) {
        "#FFFFFF"
    } else {
        "#111111"
    };
    let Some(bg) = bg.filter(|x| valid.is_match(x)) else {
        return (Some(on.into()), Some(0.85));
    };
    let other = if on == "#FFFFFF" {
        "#111111"
    } else {
        "#FFFFFF"
    };
    for k in 1..=20 {
        let a = k as f64 / 20.;
        let (x, y) = (rgb(acc), rgb(bg));
        let m = hex(std::array::from_fn(|i| x[i] * a + y[i] * (1. - a)));
        if contrast(on, &m) >= contrast(other, &m) {
            return (Some(on.into()), Some(a));
        }
    }
    (Some(on.into()), Some(1.))
}

pub fn kr_insert(value: &str, fam: &str) -> String {
    let mut v = value.trim_end();
    if !v.contains(fam)
        && let Some(m) = rx(r"^(\s*var\(\s*--[\w-]+\s*,)(.+)(\)\s*(?:!important)?\s*)$").captures(v)
    {
        return format!("{}{}{}", &m[1], kr_insert(&m[2], fam), &m[3]);
    }
    if v.contains(fam)
        || v.trim().starts_with("var(")
        || ["inherit", "initial", "unset", "revert"].contains(&v.trim())
    {
        return value.into();
    }
    let mut imp = "";
    if let Some(m) = rx(r"\s*!important\s*$").find(v) {
        imp = &v[m.start()..];
        v = &v[..m.start()]
    }
    let mut parts: Vec<String> = rx(r#"(?:"[^"]*"|'[^']*'|[^,])+"#)
        .find_iter(v)
        .map(|x| x.as_str().trim().to_owned())
        .collect();
    let system = rx(
        r"(?i)^(-apple-system|blinkmacsystemfont|system-ui|ui-[\w-]+|helvetica( neue)?|arial|segoe ui|roboto|sfmono-regular|sf mono|menlo|monaco|consolas|courier( new)?|georgia|times( new roman)?|sans-serif|serif|monospace|cursive|fantasy|emoji|apple color emoji|noto color emoji)$",
    );
    let at = parts
        .iter()
        .position(|x| system.is_match(x.trim_matches(['\'', '"', ' '])))
        .unwrap_or(parts.len());
    parts.insert(at, format!("'{fam}'"));
    format!(
        "{}{}{}",
        &v[..v.len() - v.trim_start().len()],
        parts.join(", "),
        imp
    )
}
pub fn rewrite_fonts(
    text: &str,
    display: &str,
    body: &str,
    title_kr: &str,
    body_kr: &str,
    whole_css: bool,
) -> (String, usize) {
    let mut count = 0;
    let same = display.trim().to_lowercase() == body.trim().to_lowercase();
    // One deck can contain hundreds of inline styles. Compile both declarations just once.
    static FONT: std::sync::LazyLock<fancy_regex::Regex> = std::sync::LazyLock::new(|| {
        fancy_regex::Regex::new(r"(?im)((?<![\w-])font-family\s*|(?<![\w-])font\s*|--[\w-]*font[\w-]*\s*):([^;{}]+?)(\s*(?:;|}|$))").unwrap()
    });
    static FALLBACK: std::sync::LazyLock<fancy_regex::Regex> = std::sync::LazyLock::new(|| {
        fancy_regex::Regex::new(r"(?im)((?<![\w-])--(?![\w-]*font)[\w-]+\s*):([^;{}]*?,\s*(?:sans-serif|serif|monospace|cursive|fantasy|system-ui|ui-sans-serif|ui-serif|ui-monospace))(\s*(?:;|}|$))").unwrap()
    });
    let mut css = |s: &str| {
        let mut sub = |m: &fancy_regex::Captures| {
            let prop = m.get(1).unwrap().as_str();
            let val = m.get(2).unwrap().as_str();
            let end = m.get(3).unwrap().as_str();
            let p = prop.trim().to_lowercase();
            if p.starts_with("font")
                && !p.starts_with("font-family")
                && (!rx(r"\d(px|em|rem|%|pt)\b").is_match(val) || val.trim().starts_with("var("))
            {
                return m.get(0).unwrap().as_str().to_owned();
            }
            let fam = if p.starts_with("--") {
                if rx(r"(?i)(display|head|title|serif|heading|hero|accent|^--f[dht]$|^--ff-?d)")
                    .is_match(&p)
                {
                    title_kr
                } else {
                    body_kr
                }
            } else if val.to_lowercase().contains("mono") {
                body_kr
            } else if !display.is_empty()
                && !same
                && val.to_lowercase().contains(&display.to_lowercase())
            {
                title_kr
            } else {
                body_kr
            };
            let new = kr_insert(val, fam);
            if new != val {
                count += 1
            }
            format!("{prop}:{new}{end}")
        };
        let first = FONT.replace_all(s, &mut sub);
        FALLBACK.replace_all(&first, &mut sub).into_owned()
    };
    if whole_css {
        return (css(text), count);
    }
    let first = rx(r"(?si)(<style[^>]*>)(.*?)(</style>)")
        .replace_all(text, |m: &Captures| {
            format!("{}{}{}", &m[1], css(&m[2]), &m[3])
        })
        .into_owned();
    let script = rx(r"(?si)<script\b[^>]*>.*?</script>");
    let attr = rx(r#"(?i)(\sstyle=")([^"]*)(")"#);
    let mut out = String::new();
    let mut end = 0;
    for m in script.find_iter(&first) {
        out.push_str(&attr.replace_all(&first[end..m.start()], |m: &Captures| {
            format!("{}{}{}", &m[1], css(&m[2]), &m[3])
        }));
        out.push_str(m.as_str());
        end = m.end()
    }
    out.push_str(&attr.replace_all(&first[end..], |m: &Captures| {
        format!("{}{}{}", &m[1], css(&m[2]), &m[3])
    }));
    (out, count)
}
fn tone_down(color: &str) -> String {
    let a = rgb(color);
    let gray = a.iter().sum::<f64>() / 3.;
    hex(a.map(|c| c + (gray - c) * 0.12))
}
pub fn saturation(color: &str) -> f64 {
    let [r, g, b] = rgb(color).map(|x| x / 255.);
    let max = r.max(g).max(b);
    if max == 0. {
        0.
    } else {
        (max - r.min(g).min(b)) / max
    }
}
fn accent(t: &Value) -> Option<String> {
    let mut best = None;
    let mut sat = 0.;
    if let Some(p) = t["palette"].as_object() {
        for v in p.values() {
            let v = st(v);
            if rx(r"^#[0-9a-fA-F]{6}$").is_match(v) {
                let s = saturation(v);
                if best.is_none() || s > sat {
                    best = Some(v.to_owned());
                    sat = s
                }
            }
        }
    }
    if sat > 0.25 { best } else { None }
}
fn inject(
    html: &str,
    t: &Value,
    tf: &Value,
    bf: &Value,
    brand: Option<&str>,
) -> (String, usize, usize) {
    let (mut html, n) = rewrite_fonts(
        html,
        st(&t["typography"]["display"]),
        st(&t["typography"]["body"]),
        st(&tf["family"]),
        st(&bf["family"]),
        false,
    );
    let mut links = vec![st(&tf["css"])];
    if tf["css"] != bf["css"] {
        links.push(st(&bf["css"]))
    }
    if links.len() == 2 {
        let order = crate::load("font-order.json").expect("font order compatibility data");
        if order["title_first"][st(&tf["family"])][st(&bf["family"])] == false {
            links.reverse();
        }
    }
    let links: Vec<String> = links
        .iter()
        .map(|f| format!("<link rel=\"stylesheet\" href=\"{f}\" data-meta-slide=\"font\" />"))
        .collect();
    let head = format!(
        "\n{}\n<link rel=\"stylesheet\" href=\"meta-slide.css\" data-meta-slide=\"css\" />\n<script src=\"meta-slide.js\" data-meta-slide=\"js\"></script>\n<script src=\"infographics/infographic.min.js\" data-meta-slide=\"ig\"></script>\n<script src=\"infographics/icons.js\" data-meta-slide=\"ig\"></script>\n",
        links.join("\n")
    );
    let tail = "<script src=\"infographics/meta-slide-ig.js\" data-meta-slide=\"ig\"></script>\n";
    html = if html.contains("</body>") {
        html.replacen("</body>", &format!("{tail}</body>"), 1)
    } else {
        html + tail
    };
    html = rx(r"<html(\s[^>]*)?>")
        .replacen(&html, 1, |m: &Captures| {
            rx(r#"\slang="[^"]*""#)
                .replace_all(&m[0], "")
                .replacen("<html", "<html lang=\"ko\"", 1)
        })
        .into_owned();
    html = if html.contains("</head>") {
        html.replacen("</head>", &(head + "</head>"), 1)
    } else {
        head + &html
    };
    let mut swapped = 0;
    if let Some(brand) = brand
        && let Some(a) = accent(t)
    {
        let r = rx(&format!("(?i){}", regex::escape(&a)));
        swapped = r.find_iter(&html).count();
        html = r.replace_all(&html, tone_down(brand)).into_owned()
    }
    (html, n, swapped)
}
fn copy_tree(src: &Path, dst: &Path) -> Result<()> {
    if src.is_dir() {
        fs::create_dir_all(dst)?;
        for e in fs::read_dir(src)? {
            let e = e?;
            copy_tree(&e.path(), &dst.join(e.file_name()))?
        }
    } else {
        fs::copy(src, dst)?;
    }
    Ok(())
}
fn css_files(root: &Path, out: &mut Vec<std::path::PathBuf>) -> Result<()> {
    let entries = fs::read_dir(root)?.collect::<std::io::Result<Vec<_>>>()?;
    for e in &entries {
        if e.path().is_file() && e.path().extension().is_some_and(|x| x == "css") {
            out.push(e.path())
        }
    }
    for e in entries {
        if e.path().is_dir() {
            css_files(&e.path(), out)?
        }
    }
    Ok(())
}
pub fn new(args: &[String]) -> Result<()> {
    new_inner(args, false)
}
pub fn new_quiet(args: &[String]) -> Result<()> {
    new_inner(args, true)
}
fn new_inner(args: &[String], quiet: bool) -> Result<()> {
    let pos = crate::positional(args);
    let Some(dest) = pos.first() else {
        bail!(
            "사용: new <덱폴더> --template <id> [--color id|template] [--title-font id] [--body-font id] [--brand '#hex']"
        )
    };
    let dest = crate::absolute(Path::new(dest))?;
    let ts = crate::templates()?;
    let slug = crate::opt(args, "--template").unwrap_or("None");
    let Some(t) = ts.get(slug) else {
        bail!("--template 이 없거나 모르는 템플릿: {slug}")
    };
    let fonts = crate::fonts()?;
    let title = crate::opt(args, "--title-font").unwrap_or("pretendard");
    let body = crate::opt(args, "--body-font").unwrap_or("pretendard");
    for f in [title, body] {
        if fonts.get(f).is_none() {
            bail!("모르는 서체: {f} (meta-slide fonts)")
        }
    }
    let syn = crate::opt(args, "--synopsis");
    if let Some(s) = syn
        && crate::synopses()?.get(s).is_none()
    {
        bail!("모르는 시놉시스 전략: {s} (meta-slide synopsis)")
    }
    if dest.exists()
        && fs::read_dir(&dest)?.next().is_some()
        && !args.iter().any(|x| x == "--force")
    {
        bail!(
            "{} 가 비어 있지 않습니다 — 다른 폴더나 --force",
            dest.display()
        )
    }
    fs::create_dir_all(&dest)?;
    let src = std::path::PathBuf::from(st(&t["dir"]));
    for e in fs::read_dir(&src)? {
        let e = e?;
        if e.file_name() != "template.html" {
            copy_tree(&e.path(), &dest.join(e.file_name()))?
        }
    }
    let mut html = crate::read(&src.join("template.html"))?;
    if html.contains("deck-stage.js") && !dest.join("deck-stage.js").exists() {
        fs::copy(
            crate::data().join("deck-stage.js"),
            dest.join("deck-stage.js"),
        )?;
    }
    let brand = crate::opt(args, "--brand");
    let color = crate::opt(args, "--color").unwrap_or("template");
    let cs = colors()?;
    let system = if color == "template" {
        None
    } else {
        Some(
            cs.get(color)
                .ok_or_else(|| anyhow::anyhow!("모르는 색 체계: {color} (meta-slide colors)"))?,
        )
    };
    let mut css = Vec::new();
    css_files(&dest, &mut css)?;
    let mut alltext = html.clone();
    for f in &css {
        alltext.push_str(&crate::read(f)?)
    }
    let mut recolored = 0;
    if let Some(s) = system {
        let m = recolor_map(t, s, &alltext);
        recolored = m.len();
        html = apply_recolor(&html, &m);
        for f in &css {
            fs::write(f, apply_recolor(&crate::read(f)?, &m))?
        }
    }
    let r = roles(t, &alltext);
    let pal: Vec<String> = if let Some(s) = system {
        ["primary", "accent", "secondary", "muted_fg"]
            .iter()
            .map(|k| st(&s[k]).to_owned())
            .collect()
    } else {
        let r = r.clone().unwrap_or(Roles {
            bg: String::new(),
            fg: "#333333".into(),
            saturated: vec![],
        });
        let mut p: Vec<_> = r.saturated.into_iter().take(3).collect();
        if p.is_empty() {
            p.push(r.fg.clone())
        }
        p.push(r.fg);
        p
    };
    let bg = system
        .and_then(|s| s["bg"].as_str())
        .or(t["palette"]["bg"].as_str())
        .or_else(|| r.as_ref().map(|r| r.bg.as_str()));
    let mut css_n = 0;
    for f in &css {
        let (s, n) = rewrite_fonts(
            &crate::read(f)?,
            st(&t["typography"]["display"]),
            st(&t["typography"]["body"]),
            st(&fonts[title]["family"]),
            st(&fonts[body]["family"]),
            true,
        );
        if n > 0 {
            fs::write(f, s)?;
            css_n += n
        }
    }
    let (html, n, swaps) = inject(&html, t, &fonts[title], &fonts[body], brand);
    fs::write(dest.join("deck.html"), html)?;
    let ig = dest.join("infographics");
    fs::create_dir_all(&ig)?;
    for f in [
        "infographic.min.js",
        "icons.js",
        "meta-slide-ig.js",
        "LICENSE-antv-infographic",
        "LICENSE-tabler-icons",
    ] {
        fs::copy(crate::data().join("infographics").join(f), ig.join(f))?;
    }
    let latin = st(&t["typography"]["body"]);
    let deck_font = format!(
        "{}'{}', sans-serif",
        if latin.is_empty() {
            String::new()
        } else {
            format!("'{latin}', ")
        },
        st(&fonts[body]["family"])
    );
    let (on, alpha) = ig_on(&pal, bg);
    let mut vars = pal
        .iter()
        .enumerate()
        .map(|(i, c)| format!("--ms-ig-{}: {c};", i + 1))
        .collect::<Vec<_>>()
        .join(" ");
    if let (Some(on), Some(a)) = (&on, alpha) {
        let a = if a.fract() == 0. {
            format!("{a:.1}")
        } else {
            a.to_string()
        };
        vars.push_str(&format!(" --ms-ig-on: {on}; --ms-ig-on-from: {a};"))
    }
    let css = include_str!("deck/meta.css")
        .replace("%(title)s", st(&fonts[title]["family"]))
        .replace("%(body)s", st(&fonts[body]["family"]))
        .replace("%(deck)s", &deck_font)
        .replace("%(igvars)s", &vars)
        .replace("%%", "%");
    fs::write(dest.join("meta-slide.css"), css)?;
    fs::write(dest.join("meta-slide.js"), include_str!("deck/meta.js"))?;
    let license = if t["house"] == true {
        "house(사내)".to_owned()
    } else {
        format!(
            "{} (MIT)",
            t["source"]["repo"]
                .as_str()
                .unwrap_or("zarazhangrui/beautiful-html-templates")
        )
    };
    let meta = json!({"template":slug,"template_name":t["name"],"synopsis":syn,"color":color,"title_font":title,"body_font":body,"brand":brand,"ig_palette":pal,"ig_on":[on,alpha],"created":chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%z").to_string(),"font_decls":n+css_n,"brand_swaps":swaps,"recolored":recolored,"license":license});
    fs::write(dest.join("meta-slide.json"), crate::dump(&meta, true))?;
    if !quiet {
        println!("만듦: {}", dest.join("deck.html").display());
        println!(
            "템플릿 {slug} · 색 {} · 제목 {} · 본문 {} · 서체 선언 {}곳에 한글 서체{}",
            system
                .map(|s| format!("{} (색 값 {recolored}개 교체)", st(&s["name"])))
                .unwrap_or("원래 색".into()),
            st(&fonts[title]["name"]),
            st(&fonts[body]["name"]),
            n + css_n,
            brand
                .map(|b| format!(" · 포인트 색 {swaps}곳 → 브랜드 {}", tone_down(b)))
                .unwrap_or_default()
        );
        if let Some(lay) = t["layouts"].as_array().filter(|x| !x.is_empty()) {
            println!(
                "장 레이아웃: {}",
                lay.iter()
                    .map(|x| format!("{}.{}", x["i"].as_i64().unwrap_or(0) + 1, st(&x["layout"])))
                    .collect::<Vec<_>>()
                    .join(" · ")
            )
        }
        println!(
            "다음: 개요대로 장을 복제·삭제하고 글을 바꾼 뒤 → meta-slide shots {}",
            dest.join("deck.html").display()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn before_system_fonts() {
        assert_eq!(
            kr_insert(
                "'Inter',-apple-system,Helvetica,Arial,sans-serif",
                "Pretendard"
            ),
            "'Inter', 'Pretendard', -apple-system, Helvetica, Arial, sans-serif"
        );
    }
    #[test]
    fn quoted_and_important() {
        assert_eq!(
            kr_insert("'JetBrains Mono', monospace !important", "X"),
            "'JetBrains Mono', 'X', monospace !important"
        );
        assert_eq!(
            kr_insert(" \"Cormorant Garamond\", serif", "X"),
            " \"Cormorant Garamond\", 'X', serif"
        );
    }
    #[test]
    fn var_untouched() {
        assert_eq!(kr_insert(" var(--font-body)", "X"), " var(--font-body)");
    }
    #[test]
    fn var_fallback_list() {
        assert_eq!(
            kr_insert(" var(--font-mono, \"IBM Plex Mono\", monospace)", "X"),
            " var(--font-mono, \"IBM Plex Mono\", 'X', monospace)"
        );
    }
    #[test]
    fn rewrite_style_and_attr() {
        let (s, n) = rewrite_fonts(
            "<style>h1{font-family:\"Playfair Display\", serif} p{font-family:\"Inter\", sans-serif}</style><p style=\"font-family: Inter, sans-serif\">x</p>",
            "Playfair Display",
            "Inter",
            "T",
            "B",
            false,
        );
        assert_eq!(n, 3);
        assert!(s.contains("\"Playfair Display\", 'T', serif"));
        assert!(s.contains("Inter, 'B', sans-serif\""));
    }
    #[test]
    fn css_var_role() {
        let (s, _) = rewrite_fonts(
            ":root{--font-display:'A',serif;--font-sans:'B',sans-serif}",
            "A",
            "B",
            "T",
            "BB",
            true,
        );
        assert!(s.contains("--font-display:'A', 'T', serif"));
        assert!(s.contains("--font-sans:'B', 'BB', sans-serif"));
    }
    #[test]
    fn script_strings_untouched() {
        let s = "<p style=\"font-family:'Inter',sans-serif\">a</p><script>a+='<text style=\"font-family:\\'Geist Mono\\',monospace\">'</script>";
        let (out, n) = rewrite_fonts(s, "Inter", "Inter", "Pretendard", "Pretendard", false);
        assert_eq!(n, 1);
        assert!(out.contains("'Inter', 'Pretendard', sans-serif"));
        assert!(out.contains(s.split("<script>").nth(1).unwrap()));
    }
    #[test]
    fn short_font_var() {
        let (s, n) = rewrite_fonts(
            ":root{--fd:'Sora', sans-serif;--fb:'DM', sans-serif;--bg:#000;--x: a, b}",
            "Sora",
            "DM",
            "T",
            "B",
            true,
        );
        assert_eq!(n, 2);
        assert!(s.contains("--fd:'Sora', 'T', sans-serif"));
        assert!(s.contains("--fb:'DM', 'B', sans-serif"));
        assert!(s.contains("--bg:#000"));
        assert!(s.contains("--x: a, b"));
    }
    #[test]
    fn color_contrast() {
        assert_eq!(contrast("#000000", "#FFFFFF"), 21.);
    }
    #[test]
    fn all_mixes_loaded_and_originals_untouched() {
        let cs = colors().unwrap();
        let base = crate::load("colors.json").unwrap();
        assert_eq!(base["systems"].as_object().unwrap().len(), 161);
        assert_eq!(cs.as_object().unwrap().len(), 798);
        let mixes: Vec<_> = cs
            .as_object()
            .unwrap()
            .iter()
            .filter(|(_, c)| !c["mood"].is_null())
            .collect();
        assert_eq!(mixes.len(), 637);
        assert_eq!(
            mixes
                .iter()
                .filter(|(_, c)| c["pick"] == true || c["pick"] == 1)
                .count(),
            48
        );
        for (k, c) in base["systems"].as_object().unwrap() {
            assert_eq!(&cs[k], c)
        }
        for (k, _) in mixes {
            assert!(k.starts_with("mix-"))
        }
    }
    #[test]
    fn mix_roles() {
        for (k, c) in colors().unwrap().as_object().unwrap() {
            if c["mood"].is_null() {
                continue;
            }
            for r in [
                "primary",
                "on_primary",
                "secondary",
                "on_secondary",
                "accent",
                "on_accent",
                "bg",
                "fg",
                "card",
                "card_fg",
                "muted",
                "muted_fg",
                "border",
            ] {
                assert!(rx(r"^#[0-9A-F]{6}$").is_match(st(&c[r])), "{k}/{r}")
            }
            assert_eq!(c["bg"], c["colors"][0]);
            assert_eq!(
                st(&c["scheme"]),
                if rel_lum(st(&c["bg"])) < 0.2 {
                    "dark"
                } else {
                    "light"
                }
            );
            assert!(contrast(st(&c["primary"]), st(&c["bg"])) >= 3.);
            for (a, b) in [
                ("on_primary", "primary"),
                ("on_secondary", "secondary"),
                ("on_accent", "accent"),
            ] {
                assert!(contrast(st(&c[a]), st(&c[b])) >= 4.5, "{k}/{a}")
            }
        }
    }
    #[test]
    fn recolor_keeps_structure() {
        let t =
            json!({"scheme":"light","palette":{"bg":"#FFFFFF","ink":"#111111","accent":"#E11D48"}});
        let text = ":root{--bg:#FFFFFF;--ink:#111111;--accent:#E11D48;--soft:#F3F3F3} a{color:rgba(225, 29, 72, 0.5)}";
        let cs = colors().unwrap();
        let c = &cs["healthcare-app"];
        let out = apply_recolor(text, &recolor_map(&t, c, text));
        for k in ["bg", "fg", "primary"] {
            assert!(out.contains(st(&c[k])))
        }
        assert!(rx(r"rgba\(\d+, \d+, \d+, 0\.5\)").is_match(&out));
    }
    #[test]
    fn ig_on_matches_translucent_faces() {
        assert_eq!(
            ig_on(&["#E85D26".into()], Some("#111111")),
            (Some("#111111".into()), Some(0.9))
        );
        assert_eq!(
            ig_on(&["#1E2BFA".into()], Some("#FDFAE7")),
            (Some("#FFFFFF".into()), Some(0.75))
        );
        assert_eq!(ig_on(&["var(--x)".into()], Some("#111111")), (None, None));
    }
    #[test]
    fn python_rounding() {
        assert_eq!(hex([0.5, 1.5, 2.5]), "#000202");
        assert_eq!(norm("rgba(225, 29, 72, 0.5)"), "#E11D48");
        assert_eq!(norm("#abc"), "#AABBCC");
    }
    #[test]
    fn default_tracking_95() {
        assert!(include_str!("deck/meta.css").contains("letter-spacing: -0.05em !important"));
        assert!(include_str!("deck/meta.js").contains("data-ms-fit"));
        assert!(!include_str!("deck/meta.js").contains("'tracking'"));
    }
    #[test]
    fn table_header_centered() {
        assert!(include_str!("deck/meta.css").contains("th { text-align: center !important; }"));
    }
    #[test]
    fn fit_scripts() {
        assert!(include_str!("deck/meta.js").contains("window.metaSlideFit"));
        assert!(include_str!("deck/meta.js").contains("pushedOut"));
        assert!(include_str!("deck/meta.css").contains(".ms-ig[data-ms-diagram] svg"));
    }
    #[test]
    fn new_injects_fonts_ig_and_color() {
        let temp = tempfile::tempdir().unwrap();
        let dest = temp.path().join("deck");
        new(&[
            dest.display().to_string(),
            "--template".into(),
            "broadside".into(),
            "--color".into(),
            "financial-dashboard".into(),
            "--title-font".into(),
            "pretendard".into(),
            "--body-font".into(),
            "noto-sans-kr".into(),
        ])
        .unwrap();
        let html = crate::read(&dest.join("deck.html")).unwrap();
        for marker in [
            "lang=\"ko\"",
            "infographics/meta-slide-ig.js",
            "'Pretendard'",
        ] {
            assert!(html.contains(marker));
        }
        let css = crate::read(&dest.join("meta-slide.css")).unwrap();
        for marker in ["--ms-ig-1", "keep-all"] {
            assert!(css.contains(marker));
        }
        let meta: Value =
            serde_json::from_str(&crate::read(&dest.join("meta-slide.json")).unwrap()).unwrap();
        assert_eq!(meta["color"], "financial-dashboard");
        assert!(meta["recolored"].as_u64().unwrap() > 0);
        for path in [
            "meta-slide.js",
            "infographics/infographic.min.js",
            "infographics/icons.js",
        ] {
            assert!(dest.join(path).is_file());
        }
    }
    #[test]
    fn font_pair_order_covers_all_289_pairs() {
        let fonts = crate::fonts().unwrap();
        let order = crate::load("font-order.json").unwrap();
        let fonts = fonts.as_object().unwrap();
        assert_eq!(fonts.len(), 17);
        assert_eq!(order["title_first"].as_object().unwrap().len(), 17);
        for a in fonts.values() {
            for b in fonts.values() {
                let expected = order["title_first"][st(&a["family"])][st(&b["family"])]
                    .as_bool()
                    .unwrap();
                let (html, _, _) = inject(
                    "<html><head></head><body></body></html>",
                    &json!({}),
                    a,
                    b,
                    None,
                );
                assert_eq!(
                    html.find(st(&a["css"])).unwrap() <= html.find(st(&b["css"])).unwrap(),
                    expected
                );
            }
        }
    }
}
