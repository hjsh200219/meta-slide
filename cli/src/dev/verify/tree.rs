use super::{attrs, g, line, plain, re, repr};
use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_width::UnicodeWidthChar;
#[derive(Clone, Default)]
struct Box {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    offset: usize,
    share: Option<f64>,
    errors: Vec<String>,
    count: usize,
}
impl Box {
    fn right(&self) -> f64 {
        self.x + self.w
    }
    fn bottom(&self) -> f64 {
        self.y + self.h
    }
    fn area(&self) -> f64 {
        self.w * self.h
    }
    fn contains(&self, x: f64, y: f64) -> bool {
        self.x - 1.0 <= x
            && x <= self.right() + 1.0
            && self.y - 1.0 <= y
            && y <= self.bottom() + 1.0
    }
}
fn cells(source: &str, errors: &mut Vec<String>) -> Vec<Box> {
    let mut seen: Vec<Box> = vec![];
    for c in re(r"(?i)<rect\b([^>]*)/?>").captures_iter(source) {
        let a = attrs(&c[1], true);
        let has = a.contains_key("data-share");
        if a.get("rx").map(String::as_str) != Some("2") && !has {
            continue;
        }
        let geo: Option<Vec<f64>> = ["x", "y", "width", "height"]
            .iter()
            .map(|k| a.get(*k)?.parse().ok())
            .collect();
        let Some(v) = geo else {
            if has {
                let detail = ["x", "y", "width", "height"]
                    .iter()
                    .find_map(|k| match a.get(*k) {
                        None => Some(repr(k)),
                        Some(s) if s.parse::<f64>().is_err() => {
                            Some(format!("could not convert string to float: {}", repr(s)))
                        }
                        _ => None,
                    })
                    .unwrap_or_default();
                errors.push(format!("line {}: data-share rect has missing or unparseable x/y/width/height geometry ({detail})",line(source,c.get(0).unwrap().start())));
            }
            continue;
        };
        let mut b = Box {
            x: v[0],
            y: v[1],
            w: v[2],
            h: v[3],
            offset: c.get(0).unwrap().start(),
            count: 1,
            ..Default::default()
        };
        if has && (!v.iter().all(|v| v.is_finite()) || b.w <= 0.0 || b.h <= 0.0) {
            errors.push(format!("line {}: data-share rect geometry must have finite x/y/width/height and strictly positive width/height; got x={}, y={}, width={}, height={}",line(source,b.offset),g(b.x),g(b.y),g(b.w),g(b.h)));
            continue;
        }
        if let Some(raw) = a.get("data-share") {
            match raw.parse::<f64>() {
                Err(_) => b
                    .errors
                    .push(format!("data-share {} is not numeric", repr(raw))),
                Ok(v) if !v.is_finite() => b
                    .errors
                    .push(format!("data-share {} is not finite", repr(raw))),
                Ok(v) if !(0.0 < v && v <= 100.0) => b.errors.push(format!(
                    "data-share {} must be greater than 0 and at most 100",
                    repr(raw)
                )),
                Ok(v) => b.share = Some(v),
            }
        }
        if let Some(t) = seen.iter_mut().find(|s| {
            (s.x - b.x).abs() < 0.01
                && (s.y - b.y).abs() < 0.01
                && (s.w - b.w).abs() < 0.01
                && (s.h - b.h).abs() < 0.01
        }) {
            t.count += 1;
            t.errors.extend(b.errors);
            if let (Some(x), Some(y)) = (t.share, b.share)
                && (x - y).abs() > 1e-9
            {
                t.errors.push(format!(
                    "duplicate rects declare conflicting data-share values {} and {}",
                    g(x),
                    g(y)
                ));
            }
            if t.share.is_none() {
                t.share = b.share;
            }
        } else {
            seen.push(b)
        }
    }
    seen.into_iter()
        .filter(|b| {
            b.share.is_some()
                || !b.errors.is_empty()
                || (b.area() >= 400.0 && b.w <= 900.0 && b.h <= 460.0)
        })
        .collect()
}
fn advance(s: &str, mono: bool) -> f64 {
    s.chars()
        .map(|c| {
            if matches!(
                get_general_category(c),
                GeneralCategory::NonspacingMark | GeneralCategory::EnclosingMark
            ) {
                0.0
            } else if c.width() == Some(2) {
                1.0
            } else if mono {
                0.62
            } else {
                0.60
            }
        })
        .sum()
}
fn label(a: &std::collections::BTreeMap<String, String>, body: &str) -> Option<Box> {
    let x = a.get("x")?.parse::<f64>().ok()?;
    let y = a.get("y")?.parse::<f64>().ok()?;
    let size = a
        .get("font-size")
        .map(String::as_str)
        .unwrap_or("12")
        .parse::<f64>()
        .ok()?;
    let text = plain(body);
    if text.is_empty() {
        return None;
    }
    let width = size
        * advance(
            &text,
            a.get("font-family")
                .is_some_and(|s| s.to_lowercase().contains("mono")),
        );
    let anchor = a.get("text-anchor").map(String::as_str).unwrap_or("start");
    if let Some(t) = a.get("transform").filter(|s| !s.is_empty()) {
        let c = re(r"rotate\(\s*(-?[\d.]+)").captures(t)?;
        let deg = c[1].parse::<f64>().ok()?;
        if (deg.abs() - 90.0).abs() > 0.01 {
            return None;
        }
        let top = match anchor {
            "middle" => y - width / 2.0,
            "end" => y,
            _ => y - width,
        };
        return Some(Box {
            x: x - size * 0.74,
            y: top,
            w: size,
            h: width,
            ..Default::default()
        });
    }
    let left = match anchor {
        "middle" => x - width / 2.0,
        "end" => x - width,
        _ => x,
    };
    Some(Box {
        x: left,
        y: y - size * 0.74,
        w: width,
        h: size,
        ..Default::default()
    })
}
fn host(cells: &[Box], x: f64, y: f64) -> Option<usize> {
    cells
        .iter()
        .enumerate()
        .filter(|(_, b)| b.contains(x, y))
        .min_by(|(_, a), (_, b)| a.area().total_cmp(&b.area()))
        .map(|(i, _)| i)
}
fn over(host: &Box, b: &Box, eps: f64) -> String {
    [
        ("left", host.x - b.x),
        ("top", host.y - b.y),
        ("right", b.right() - host.right()),
        ("bottom", b.bottom() - host.bottom()),
    ]
    .into_iter()
    .filter(|(_, v)| *v > eps)
    .map(|(s, v)| format!("{v:.1} {s}"))
    .collect::<Vec<_>>()
    .join(" / ")
}
pub(super) fn check(raw: &str) -> Vec<String> {
    let source = re(r"(?s)<!--.*?(?:-->|$)")
        .replace_all(raw, |c: &regex::Captures| {
            format!(
                "<!--{}-->",
                "\n".repeat(c[0].bytes().filter(|b| *b == b'\n').count())
            )
        })
        .into_owned();
    let mut e = vec![];
    let cs = cells(&source, &mut e);
    let name = "treemap.html";
    for s in &mut e {
        *s = format!("{name}:{s}");
    }
    if cs.len() < 3 {
        e.push(format!("{name}: expected at least 3 parseable treemap cells, found {} — the area contract cannot be verified",cs.len()));
        return e;
    }
    let mut labels = vec![vec![]; cs.len()];
    for c in re(r"(?is)<text\b([^>]*)>(.*?)</text>").captures_iter(&source) {
        let a = attrs(&c[1], true);
        let mut invalid = false;
        let mut unsupported = false;
        for k in ["x", "y", "font-size"] {
            let raw = if k == "font-size" {
                Some(a.get(k).map(String::as_str).unwrap_or("12"))
            } else {
                a.get(k).map(String::as_str)
            };
            if let Some(raw) = raw {
                match raw.parse::<f64>() {
                    Ok(v) => invalid |= !v.is_finite() || (k == "font-size" && v <= 0.0),
                    Err(_) => unsupported = true,
                }
            }
        }
        if invalid {
            e.push(format!(
                "{name}:{}: expected finite label geometry and a positive font-size",
                line(&source, c.get(0).unwrap().start())
            ));
            continue;
        }
        if unsupported {
            continue;
        }
        let Some(b) = label(&a, &c[2]) else { continue };
        let (x, y) = (a["x"].parse().unwrap(), a["y"].parse().unwrap());
        let Some(i) = host(&cs, x, y) else { continue };
        labels[i].push(plain(&c[2]));
        let detail = over(&cs[i], &b, 1.0);
        if !detail.is_empty() {
            e.push(format!("{name}:{}: label {} overflows its {}x{} cell by {detail} — drop the label or merge the cell into a named Other",line(&source,c.get(0).unwrap().start()),repr(&plain(&c[2]).chars().take(38).collect::<String>()),g(cs[i].w),g(cs[i].h)));
        }
    }
    for c in re(r"(?i)<circle\b([^>]*)/?>").captures_iter(&source) {
        let a = attrs(&c[1], true);
        let geo: Option<Vec<f64>> = ["cx", "cy", "r"]
            .iter()
            .map(|k| a.get(*k)?.parse().ok())
            .collect();
        let Some(v) = geo else { continue };
        if !(4.0..=6.0).contains(&v[2]) {
            continue;
        }
        let Some(i) = host(&cs, v[0], v[1]) else {
            continue;
        };
        let b = Box {
            x: v[0] - v[2],
            y: v[1] - v[2],
            w: 2.0 * v[2],
            h: 2.0 * v[2],
            ..Default::default()
        };
        let detail = over(&cs[i], &b, 0.01);
        if !detail.is_empty() {
            e.push(format!("{name}:{}: information marker overflows its {}x{} cell by {detail} — drop the marker and identify the sliver in the legend",line(&source,c.get(0).unwrap().start()),g(cs[i].w),g(cs[i].h)));
        }
    }
    for b in &cs {
        for error in &b.errors {
            e.push(format!(
                "{name}:{}: cell {}x{} has invalid share metadata: {error}",
                line(&source, b.offset),
                g(b.w),
                g(b.h)
            ));
        }
        if b.count > 2 {
            e.push(format!("{name}:{}: cell {}x{} is painted by {} duplicate rects — expected at most a mask/body pair",line(&source,b.offset),g(b.w),g(b.h),b.count));
        }
    }
    let undeclared: Vec<_> = cs
        .iter()
        .filter(|b| b.share.is_none() && b.errors.is_empty())
        .collect();
    if !undeclared.is_empty() {
        for b in undeclared {
            e.push(format!("{name}:{}: cell {}x{} has no data-share, so its area is unverifiable — every treemap cell must declare its share of the whole, including cells too small to label",line(&source,b.offset),g(b.w),g(b.h)));
        }
        return e;
    }
    let total: f64 = cs.iter().map(Box::area).sum();
    if !total.is_finite() || total <= 0.0 {
        e.push(format!(
            "{name}: parsed cell area total must be finite and positive; got {}",
            g(total)
        ));
        return e;
    }
    if cs.iter().any(|b| !b.errors.is_empty()) {
        return e;
    }
    let shares: f64 = cs.iter().filter_map(|b| b.share).sum();
    if !(99.0..=101.0).contains(&shares) {
        e.push(format!("{name}: data-share values total {}%, not approximately 100% — every cell must declare its share of the same whole",g(shares)));
        return e;
    }
    let pct = fancy_regex::Regex::new(
        r"(?<![\w.+\-−])(?<!\d,)(?P<num>[-+−]?(?:\d[\d,]*(?:\.\d*)?|\.\d+)(?:[eE][-+]?\d+)?)\s*%",
    )
    .unwrap();
    for (i, b) in cs.iter().enumerate() {
        let area = b.area() / total * 100.0;
        let declared = b.share.unwrap() / shares * 100.0;
        let relative = (area - declared) / declared * 100.0;
        let prefix = format!(
            "{name}:{}: cell {}x{}",
            line(&source, b.offset),
            g(b.w),
            g(b.h)
        );
        if relative.abs() > 8.0 {
            e.push(format!("{prefix} draws {area:.2}% of the area but declares {declared:.2}% — {relative:+.1}% relative. Area is the only encoding; resize the cell"));
        }
        let text = labels[i].join(" ");
        let matches: Vec<_> = pct.captures_iter(&text).filter_map(Result::ok).collect();
        let consumed: Vec<_> = matches
            .iter()
            .map(|c| c.get(0).unwrap().end() - 1)
            .collect();
        if text.match_indices('%').any(|(i, _)| !consumed.contains(&i)) {
            e.push(format!("{name}:{}: percentage claim is not a complete numeric token — every percent sign must be parsed",line(&source,b.offset)));
        }
        let mut values: Vec<f64> = vec![];
        for c in matches {
            match c["num"]
                .replace(',', "")
                .replace('−', "-")
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
            {
                None => e.push(format!(
                    "{name}:{}: percentage claim {} must be finite numeric",
                    line(&source, b.offset),
                    repr(&c[0])
                )),
                Some(v) => {
                    if !values.iter().any(|n| (v - *n).abs() <= 1e-9) {
                        values.push(v)
                    }
                }
            }
        }
        if values.len() > 1 {
            e.push(format!("{prefix} has conflicting percentage claims ({}) — every hosted label must state the same share",values.iter().map(|v|format!("{}%",g(*v))).collect::<Vec<_>>().join(", ")));
            continue;
        }
        if let Some(v) = values.first()
            && (v - declared).abs() > 1.0
        {
            e.push(format!("{prefix} is labelled {}% but declares {declared:.2}% — the label and data-share must state the same fact",g(*v)));
        }
    }
    e
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hangul_and_combining_width() {
        assert_eq!(advance("한글", false), 2.0);
        assert_eq!(advance("e\u{301}", false), 0.6);
        assert_eq!(advance("Ａ", false), 1.0);
    }
    #[test]
    fn rejects_missing_share() {
        assert!(
            check("<svg><rect rx=\"2\" x=\"0\" y=\"0\" width=\"100\" height=\"100\"/></svg>")[0]
                .contains("found 1")
        );
    }
}
