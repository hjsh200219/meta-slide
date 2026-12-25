use super::{g, line, number, re, repr};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Default)]
struct Element {
    tag: String,
    a: BTreeMap<String, String>,
    offset: usize,
    line: usize,
    body: String,
    ancestor: Option<String>,
}
#[derive(Default)]
struct Doc {
    lines: Vec<Element>,
    texts: Vec<Element>,
    styles: Vec<Element>,
    named: Vec<Element>,
}
#[derive(Clone)]
struct Series {
    name: String,
    from: f64,
    to: f64,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    line: usize,
}
impl Series {
    fn value(&self, end: &str) -> f64 {
        if end == "from" { self.from } else { self.to }
    }
    fn y(&self, end: &str) -> f64 {
        if end == "from" { self.y1 } else { self.y2 }
    }
    fn x(&self, end: &str) -> f64 {
        if end == "from" { self.x1 } else { self.x2 }
    }
}
fn moving(css: &str) -> Option<(String, usize)> {
    let stripped = re(r"(?s)/\*.*?\*/").replace_all(css, |c: &regex::Captures| {
        c[0].bytes()
            .map(|c| if c == b'\n' { '\n' } else { ' ' })
            .collect::<String>()
    });
    let c=re(r"(?i)(?:^|[{;}\n])\s*(?:-(?:webkit|moz|ms|o)-)?(?P<p>transform|translate|rotate|scale|x1|y1|x2|y2|x|y|offset(?:-(?:path|distance|position|anchor|rotate))?)\s*:").captures(&stripped)?;
    Some((c["p"].to_lowercase(), c.name("p").unwrap().start()))
}
fn carrier(a: &BTreeMap<String, String>) -> Option<String> {
    if let Some(t) = a.get("transform") {
        return Some(format!("transform={}", repr(t)));
    }
    let s = a.get("style")?;
    let (p, _) = moving(s)?;
    Some(format!("style={} (the {p} property)", repr(s)))
}
fn tag_end(source: &str, start: usize) -> Option<usize> {
    let rest = &source[start - 1..];
    if !source[start..].starts_with(|c: char| c.is_ascii_alphabetic()) {
        return source[start..].find('>').map(|i| start + i);
    }
    // Python HTMLParser's tolerant tag grammar permits a quote inside an
    // attribute name after a malformed quoted value. Tracking quote parity
    // would consume the following element and silently drop the series.
    static TAG: std::sync::OnceLock<fancy_regex::Regex> = std::sync::OnceLock::new();
    let pattern = TAG.get_or_init(||fancy_regex::Regex::new(r#"(?s)^<[a-zA-Z][^\t\n\r\x0c />\x00]*(?:[\s/]*(?:(?<=['"\s/])[^\s/>][^\s/=>]*(?:\s*=+\s*(?:'[^']*'|"[^"]*"|(?!['"])[^>\s]*)\s*)?(?:\s|/(?!>))*)*)?\s*"#).expect("HTML tag grammar"));
    let m = pattern.find(rest).ok()??;
    if rest[m.end()..].starts_with('>') {
        Some(start - 1 + m.end())
    } else if rest[m.end()..].starts_with("/>") {
        Some(start + m.end())
    } else {
        None
    }
}
fn parse_attrs(raw: &str) -> BTreeMap<String, String> {
    let mut a = BTreeMap::new();
    let pat = re(r#"(?s)([^\s=/>]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?"#);
    for c in pat.captures_iter(raw) {
        let key = c[1].to_lowercase();
        let value = c
            .get(2)
            .or_else(|| c.get(3))
            .or_else(|| c.get(4))
            .map(|v| v.as_str())
            .unwrap_or("");
        a.entry(key)
            .or_insert_with(|| html_escape::decode_html_entities(value).into_owned());
    }
    a
}
fn parse(source: &str) -> Doc {
    let mut doc = Doc::default();
    let mut elements: Vec<Element> = vec![];
    let mut groups: Vec<(String, Option<String>)> = vec![];
    let mut open: Vec<(String, usize)> = vec![];
    let mut pos = 0;
    while pos < source.len() {
        let rest = &source[pos..];
        if rest.starts_with("<!--") {
            pos += rest.find("-->").map(|i| i + 3).unwrap_or(rest.len());
            continue;
        }
        if rest.starts_with('<') {
            let Some(end) = tag_end(source, pos + 1) else {
                break;
            };
            let raw = &source[pos + 1..end];
            let close = raw.starts_with('/');
            let body = raw.trim_start_matches('/').trim_start();
            let name_end = body
                .find(|c: char| c.is_whitespace() || c == '/')
                .unwrap_or(body.len());
            let tag = body[..name_end].to_lowercase();
            if close {
                let stack = if ["g", "svg"].contains(&tag.as_str()) {
                    &mut groups
                } else {
                    pos = end + 1;
                    if let Some(i) = open.iter().rposition(|(s, _)| *s == tag) {
                        open.truncate(i);
                    }
                    continue;
                };
                if let Some(i) = stack.iter().rposition(|(s, _)| *s == tag) {
                    stack.truncate(i);
                }
            } else {
                let a = parse_attrs(&body[name_end..]);
                let selfclose = raw.trim_end().ends_with('/');
                if ["g", "svg"].contains(&tag.as_str()) {
                    if !selfclose {
                        let how = if a.contains_key("transform") {
                            Some("an ancestor <g>/<svg> transform".into())
                        } else if carrier(&a).is_some() {
                            Some("an ancestor <g>/<svg> style transform".into())
                        } else {
                            None
                        };
                        groups.push((tag.clone(), how));
                    }
                } else if ["line", "text", "style", "title", "desc"].contains(&tag.as_str()) {
                    let e = Element {
                        tag: tag.clone(),
                        a,
                        offset: pos,
                        line: line(source, pos),
                        body: String::new(),
                        ancestor: groups.iter().rev().find_map(|(_, h)| h.clone()),
                    };
                    let idx = elements.len();
                    elements.push(e);
                    if tag != "line" && !selfclose {
                        open.push((tag.clone(), idx));
                    }
                }
                if ["script", "style"].contains(&tag.as_str()) && !selfclose {
                    let closer = format!("</{tag}");
                    let remaining = &source[end + 1..];
                    let low = remaining.to_lowercase();
                    if let Some(i) = low.find(&closer) {
                        if tag == "style"
                            && let Some((_, idx)) = open.last()
                        {
                            elements[*idx].body.push_str(&remaining[..i]);
                        }
                        pos = end + 1 + i;
                        continue;
                    } else {
                        break;
                    }
                }
            }
            pos = end + 1;
        } else {
            let n = rest.find('<').unwrap_or(rest.len());
            if let Some((_, i)) = open.last() {
                elements[*i]
                    .body
                    .push_str(&html_escape::decode_html_entities(&rest[..n]));
            }
            pos += n;
        }
    }
    for e in elements {
        match e.tag.as_str() {
            "line" => doc.lines.push(e),
            "text" => doc.texts.push(e),
            "style" => doc.styles.push(e),
            _ => doc.named.push(e),
        }
    }
    doc
}
fn num(s: &str) -> Option<f64> {
    number(&s.replace(',', ""))
}
fn printed(s: &str) -> (Option<f64>, &'static str) {
    let c =
        re(r"[-+]?(?:\d{1,3}(?:,\d{3})+(?:\.\d+)?|\d+(?:\.\d+)?|\.\d+)(?:[eE][-+]?\d+)?").find(s);
    let Some(c) = c else {
        return (None, "prints no number");
    };
    let outside = format!("{}{}", &s[..c.start()], &s[c.end()..]);
    if re(r"\d").is_match(&outside) {
        return (None, "prints more than one numeric token");
    }
    match num(c.as_str()) {
        Some(n) => (Some(n), ""),
        None => (None, "prints a number this checker cannot read"),
    }
}
fn median(mut vs: Vec<f64>) -> f64 {
    vs.sort_by(f64::total_cmp);
    if vs.len() % 2 == 1 {
        vs[vs.len() / 2]
    } else {
        (vs[vs.len() / 2 - 1] + vs[vs.len() / 2]) / 2.0
    }
}
fn fit(ps: &[(f64, f64)]) -> Option<(f64, f64)> {
    let mut slopes = vec![];
    for (i, (va, ya)) in ps.iter().enumerate() {
        for (vb, yb) in &ps[i + 1..] {
            if vb != va {
                slopes.push((yb - ya) / (vb - va));
            }
        }
    }
    if slopes.is_empty() {
        return None;
    }
    let slope = median(slopes);
    Some((
        slope,
        median(ps.iter().map(|(v, y)| y - slope * v).collect()),
    ))
}
fn parse_series(d: &Doc, e: &mut Vec<String>, name: &str) -> Vec<Series> {
    let mut ss = vec![];
    for el in &d.lines {
        let Some(label) = el.a.get("data-series") else {
            continue;
        };
        let keys = ["data-from", "data-to", "x1", "y1", "x2", "y2"];
        let missing: Vec<_> = keys
            .iter()
            .filter(|k| !el.a.contains_key(**k))
            .copied()
            .collect();
        if !missing.is_empty() {
            e.push(format!("{name}:{}: series {} declares data-series but is missing {} — a series line must state both values and both endpoints or it cannot be verified",el.line,repr(label),missing.join(", ")));
            continue;
        }
        let values: Option<Vec<_>> = keys.iter().map(|k| num(&el.a[*k])).collect();
        let Some(v) = values else {
            e.push(format!("{name}:{}: series {} has a value or coordinate that is not a finite number — cannot verify its slope",el.line,repr(label)));
            continue;
        };
        ss.push(Series {
            name: label.clone(),
            from: v[0],
            to: v[1],
            x1: v[2],
            y1: v[3],
            x2: v[4],
            y2: v[5],
            line: el.line,
        });
    }
    ss
}
fn scale(ss: &[Series], e: &mut Vec<String>, name: &str) {
    let left: Vec<_> = ss.iter().map(|s| (s.from, s.y1)).collect();
    let right: Vec<_> = ss.iter().map(|s| (s.to, s.y2)).collect();
    let all: Vec<_> = left.iter().chain(&right).copied().collect();
    let min = all.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let max = all.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let (lf, rf) = (fit(&left), fit(&right));
    let ln = ss[0].line;
    if [lf, rf]
        .iter()
        .flatten()
        .any(|(s, i)| *s == 0.0 || !s.is_finite() || !i.is_finite())
    {
        e.push(format!("{name}:{ln}: a value axis has a zero or non-finite scale — distinct values must map to distinct finite positions"));
        return;
    }
    match (lf, rf) {
        (Some(l), Some(r)) => {
            let drift = (l.0 - r.0).abs() * (max - min);
            if drift > 1.0 {
                e.push(format!("{name}:{ln}: the two axes are not on the same scale — {} px/unit on the left against {} on the right, which puts the same value up to {drift:.1} px apart across the plotted range. Both axes must use one scale or every slope is a lie",sig4(l.0),sig4(r.0)));
                return;
            }
            let mid = (max + min) / 2.0;
            let drift = (l.0 * mid + l.1 - (r.0 * mid + r.1)).abs();
            if drift > 0.5 {
                e.push(format!("{name}:{ln}: the two axes share a scale but not an origin — offset by {drift:.1} px at mid-domain. A shifted axis tilts every slope by the same amount, so the comparison between series survives and every rate is wrong"));
                return;
            }
        }
        (None, None) => {
            e.push(format!("{name}:{ln}: neither axis has two distinct values, so the scale cannot be derived and no slope here is verifiable"));
            return;
        }
        _ => (),
    }
    if all.len() >= 4 {
        for (i, (value, drawn)) in all.iter().enumerate() {
            let peers: Vec<_> = all
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, p)| *p)
                .collect();
            if let Some((slope, intercept)) = fit(&peers) {
                let expected = slope * value + intercept;
                if (drawn - expected).abs() > 1.0 {
                    let s = &ss[i % ss.len()];
                    let end = if i < ss.len() { "from" } else { "to" };
                    e.push(format!("{name}:{}: series {} draws its {end} endpoint ({}) at y={} where the shared scale its peers describe puts {} at y={expected:.1} — off by {:.1} px. Do not move a point to make room for its label",s.line,repr(&s.name),g(*value),g(*drawn),g(*value),(drawn-expected).abs()));
                }
            }
        }
    }
}
fn sig4(v: f64) -> String {
    super::general(v, 4)
}
pub(super) fn in_scope(filename: &str, source: &str) -> bool {
    if filename.starts_with("example-slopegraph") {
        return true;
    }
    let uncommented = re(r"(?s)<!--.*?-->").replace_all(source, "");
    if re(r"(?i)<line\b[^>]*\bdata-series\s*=").is_match(&uncommented) {
        return true;
    }
    let doc = parse(source);
    if doc.lines.iter().any(|el| el.a.contains_key("data-series")) {
        return true;
    }
    let named = doc
        .named
        .iter()
        .map(|el| el.body.trim())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    named.contains("slopegraph") || named.contains("slope graph")
}
pub(super) fn check(source: &str) -> Vec<String> {
    let name = "slopegraph.html";
    let d = parse(source);
    let mut e = vec![];
    let uncommented = re(r"(?s)<!--.*?-->").replace_all(source, "");
    let declared = re(r"(?i)<line\b[^>]*\bdata-series\s*=").is_match(&uncommented);
    if declared && !d.lines.iter().any(|e| e.a.contains_key("data-series")) {
        e.push(format!("{name}: declares data-series on a <line> but no complete <line> could be parsed — an unclosed attribute quote swallows the tag; fix the markup. Refusing to report OK on a file this checker could not read"));
        return e;
    }
    let ss = parse_series(&d, &mut e, name);
    if ss.len() < 2 {
        e.push(format!("{name}: presents as a slopegraph but declares {} verifiable series — every line needs data-series with data-from and data-to. Refusing to report OK on a file this checker could not read",ss.len()));
        return e;
    }
    for el in d
        .lines
        .iter()
        .filter(|el| el.a.contains_key("data-series"))
        .chain(
            d.texts
                .iter()
                .filter(|el| el.a.contains_key("data-series") || el.a.contains_key("data-axis")),
        )
    {
        let what = if el.tag == "line" {
            format!("series {}", repr(&el.a["data-series"]))
        } else {
            format!(
                "a bound label ({})",
                el.body.trim().chars().take(20).collect::<String>()
            )
        };
        if let Some(how) = carrier(&el.a).or_else(|| el.ancestor.clone()) {
            e.push(format!("{name}:{}: {what} carries {how} — this checker validates raw x/y attributes, so a transform moves the rendered mark away from the number it was checked against. Bake the offset into the coordinates instead",el.line));
        }
    }
    for el in &d.styles {
        if let Some((prop, pos)) = moving(&el.body) {
            let ln = el.line
                + el.body[..pos.min(el.body.len())]
                    .bytes()
                    .filter(|b| *b == b'\n')
                    .count();
            e.push(format!("{name}:{ln}: a CSS `{prop}` declaration — this checker cannot tell which marks it applies to, and a transform on verified geometry invalidates every coordinate here. Remove it, or bake the offset into the coordinates"));
        }
    }
    for (attr, end) in [("x1", "from"), ("x2", "to")] {
        let mut ps: Vec<f64> = ss.iter().map(|s| crate::round(s.x(end), 3)).collect();
        ps.sort_by(f64::total_cmp);
        ps.dedup();
        if ps.len() > 1 {
            e.push(format!("{name}:{}: series do not share one {attr} — found {} ({}). Every line must run between the same two axes or the slopes are not comparable",ss[0].line,ps.iter().map(|v|g(*v)).collect::<Vec<_>>().join("/"),ss.iter().map(|s|format!("{} at {}",s.name,g(s.x(end)))).collect::<Vec<_>>().join(", ")));
        }
    }
    scale(&ss, &mut e, name);
    type BoundLabel = (
        (String, String, String),
        (String, Option<f64>, usize, usize),
    );
    let mut bound: Vec<BoundLabel> = vec![];
    let mut seen = BTreeSet::new();
    for el in &d.texts {
        let (Some(label), Some(end)) = (el.a.get("data-series"), el.a.get("data-end")) else {
            continue;
        };
        let role = el.a.get("data-role").cloned().unwrap_or("value".into());
        let key = (label.clone(), end.clone(), role.clone());
        if !seen.insert(key.clone()) {
            e.push(format!("{name}:{}: a second {end} {role} label for series {} — one endpoint, one label, or the figure states two things about one point",el.line,repr(label)));
            continue;
        }
        bound.push((
            key,
            (
                el.body.trim().into(),
                el.a.get("y").and_then(|s| num(s)),
                el.offset,
                el.line,
            ),
        ));
    }
    bound.sort_by_key(|(_, (_, _, offset, _))| *offset);
    for ((label, end, role), (body, y, _, ln)) in &bound {
        if !ss.iter().any(|s| s.name == *label) {
            e.push(format!("{name}:{ln}: a {role} label names series {}, which no line declares — a label with no mark is not verifiable and reads as data",repr(label)));
            continue;
        }
        if !["from", "to"].contains(&end.as_str()) {
            e.push(format!("{name}:{ln}: label for series {} has data-end={}, which is neither 'from' nor 'to'",repr(label),repr(end)));
            continue;
        }
        if let Some(y) = y {
            let own = ss
                .iter()
                .filter(|s| s.name == *label)
                .map(|s| (y - s.y(end)).abs())
                .fold(f64::INFINITY, f64::min);
            if let Some(other) = ss
                .iter()
                .find(|s| s.name != *label && (y - s.y(end)).abs() < own - 0.5)
            {
                e.push(format!("{name}:{ln}: the {end} {role} label for series {} is drawn at y={}, nearer {}'s endpoint than its own — a label on the wrong row renames the line",repr(label),g(*y),repr(&other.name)));
            }
        }
        let _ = body;
    }
    for s in &ss {
        for end in ["from", "to"] {
            let get = |role: &str| {
                bound
                    .iter()
                    .find(|((label, en, ro), _)| label == &s.name && en == end && ro == role)
                    .map(|(_, v)| v)
            };
            if let Some((body, _, _, ln)) = get("value") {
                let (shown, reason) = printed(body);
                if let Some(v) = shown {
                    if (v - s.value(end)).abs() > 0.001 {
                        e.push(format!("{name}:{ln}: series {} prints {} at its {end} endpoint but declares {} — the label and the geometry must state one number",repr(&s.name),repr(body),g(s.value(end))));
                    }
                } else {
                    e.push(format!("{name}:{ln}: the {end} endpoint label for {} {reason} ({}) — label both endpoints with one complete value each",repr(&s.name),repr(&body.chars().take(28).collect::<String>())));
                }
            } else {
                e.push(format!("{name}:{}: series {} prints no {end} endpoint value — a slopegraph must label both ends, or the reader has a slope and no magnitude",s.line,repr(&s.name)));
            }
            if let Some((body, _, _, ln)) = get("name") {
                if body != &s.name {
                    e.push(format!("{name}:{ln}: a name label bound to series {} reads {} — the visible name and the binding must agree",repr(&s.name),repr(&body.chars().take(28).collect::<String>())));
                }
            } else {
                e.push(format!("{name}:{}: series {} has no {end} name label (data-role=\"name\") — a slopegraph names every series at both ends, and an unbound name can be swapped with another row undetected",s.line,repr(&s.name)));
            }
        }
    }
    let mut captions: BTreeMap<String, (Option<f64>, String, Option<String>, usize)> =
        BTreeMap::new();
    for el in &d.texts {
        let Some(end) = el.a.get("data-axis") else {
            continue;
        };
        if !["from", "to"].contains(&end.as_str()) {
            e.push(format!(
                "{name}:{}: a state caption has data-axis={}, which is neither 'from' nor 'to'",
                el.line,
                repr(end)
            ));
            continue;
        }
        if captions.contains_key(end) {
            e.push(format!(
                "{name}:{}: a second {} state caption — one axis, one caption",
                el.line,
                repr(end)
            ));
            continue;
        }
        captions.insert(
            end.clone(),
            (
                el.a.get("x").and_then(|s| num(s)),
                el.body.trim().into(),
                el.a.get("data-state").cloned(),
                el.line,
            ),
        );
    }
    for end in ["from", "to"] {
        let Some((x, body, declared, ln)) = captions.get(end) else {
            e.push(format!("{name}: no {} state caption (data-axis={}) — an unbound caption pair can be swapped, which reverses the reading of the whole figure",repr(end),repr(end)));
            continue;
        };
        let expected = ss[0].x(end);
        if x.is_none_or(|v| (v - expected).abs() > 0.5) {
            e.push(format!("{name}:{ln}: the {} state caption ({}) is drawn at x={} but its axis is at x={} — the captions are swapped or misplaced, which reverses the direction every slope is read in",repr(end),repr(&body.chars().take(20).collect::<String>()),x.map(g).unwrap_or("?".into()),g(expected)));
        }
        match declared{None=>e.push(format!("{name}:{ln}: the {} state caption ({}) has no data-state — its visible text is unbound, so it can be exchanged with the other caption and nothing here would notice",repr(end),repr(&body.chars().take(20).collect::<String>()))),Some(v)if body!=v=>e.push(format!("{name}:{ln}: the {} state caption reads {} but declares data-state={} — the visible caption and its binding must agree",repr(end),repr(&body.chars().take(20).collect::<String>()),repr(v))),_=>()}
    }
    if let (Some(a), Some(b)) = (captions.get("from"), captions.get("to"))
        && !a.1.is_empty()
        && a.1 == b.1
    {
        e.push(format!("{name}:{}: both state captions read {} — two states the reader cannot tell apart is not a comparison",b.3,repr(&a.1)));
    }
    e
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_attributes_keep_first() {
        let d = parse("<svg><line DATA-SERIES='A' y2='9' y2='2'/></svg>");
        assert_eq!(d.lines[0].a["y2"], "9");
    }
    #[test]
    fn quoted_bracket_ancestor_transform() {
        let d = parse(
            "<svg><g data-note='>' transform='translate(0 80)'><line data-series=A/></g></svg>",
        );
        assert!(d.lines[0].ancestor.is_some());
    }
    #[test]
    fn numeric_tokens_are_complete() {
        assert_eq!(printed("512,000ms").0, Some(512000.0));
        assert!(printed("5 then 12").0.is_none());
    }
    #[test]
    fn css_comments_do_not_hide_movement() {
        assert_eq!(
            moving("/**/transform:translateY(8px)").unwrap().0,
            "transform"
        );
    }
}
