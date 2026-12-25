use super::{attrs, g, number, plain, re, repr};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{ToPrimitive, Zero};
#[derive(Clone)]
struct Bar {
    role: String,
    v: BigRational,
    name: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    fill: String,
    stroke: String,
    i: usize,
}
impl Bar {
    fn value(&self) -> f64 {
        self.v.to_f64().unwrap_or(f64::INFINITY)
    }
    fn bottom(&self) -> f64 {
        self.y + self.h
    }
    fn right(&self) -> f64 {
        self.x + self.w
    }
    fn label(&self) -> String {
        format!("{} (bar {})", repr(&self.name), self.i + 1)
    }
}
fn exact(raw: &str) -> Option<BigRational> {
    let projected = number(raw)?;
    let clean = raw.trim().replace('_', "");
    let text = clean.as_str();
    if projected == 0.0 {
        let coefficient = text.split(['e', 'E']).next()?;
        return coefficient
            .chars()
            .all(|c| ['0', '.', '+', '-'].contains(&c))
            .then(BigRational::zero);
    }
    let (coef, exp) = text
        .split_once(['e', 'E'])
        .map(|(a, b)| Some((a, b.parse::<i32>().ok()?)))
        .unwrap_or(Some((text, 0)))?;
    let neg = coef.starts_with('-');
    let coef = coef.trim_start_matches(['+', '-']);
    let (whole, frac) = coef.split_once('.').unwrap_or((coef, ""));
    if whole.is_empty() && frac.is_empty() {
        return None;
    }
    let digits = format!("{whole}{frac}");
    let mut value = digits.parse::<BigInt>().ok()?;
    if neg {
        value = -value;
    }
    if projected == 0.0 && !value.is_zero() {
        return None;
    }
    let power = exp.checked_sub(frac.len() as i32)?;
    if power >= 0 {
        Some(BigRational::from_integer(
            value * BigInt::from(10u8).pow(power as u32),
        ))
    } else {
        Some(BigRational::new(
            value,
            BigInt::from(10u8).pow((-power) as u32),
        ))
    }
}
fn signed(raw: &str) -> (Option<BigRational>, bool) {
    let t = raw.trim();
    match t.chars().next() {
        Some('+') => (exact(t[1..].trim()), true),
        Some('-') => (exact(t[1..].trim()).map(|x| -x), true),
        Some('−') => (exact(t['−'.len_utf8()..].trim()).map(|x| -x), true),
        _ => (exact(t), false),
    }
}
fn carrier(a: &std::collections::BTreeMap<String, String>) -> Option<String> {
    if let Some(t) = a.get("transform") {
        return Some(format!("transform={}", repr(t)));
    }
    let s = a.get("style")?;
    let c=re(r"(?i)(?:^|[{;}\n])\s*(?:-(?:webkit|moz|ms|o)-)?(?P<prop>transform|translate|rotate|scale|x|y|offset(?:-(?:path|distance|position|anchor|rotate))?)\s*:").captures(s)?;
    Some(format!(
        "style={} (the {} property)",
        repr(s),
        c["prop"].to_lowercase()
    ))
}
fn transforms(source: &str, errors: &mut Vec<String>) {
    let source = re(r"(?s)<!--.*?-->").replace_all(source, "");
    let source = source.as_ref();
    let mut spans = vec![];
    let mut stack = vec![];
    for c in re(r"(?i)<(?P<close>/)?(?:g|svg)\b(?P<a>[^>]*?)>").captures_iter(source) {
        let m = c.get(0).unwrap();
        if c.name("close").is_some() {
            if let Some((start, Some(how))) = stack.pop() {
                spans.push((start, m.start(), how));
            }
        } else if !c["a"].ends_with('/') {
            stack.push((m.start(), carrier(&attrs(&c["a"], false))));
        }
    }
    for (s, h) in stack {
        if let Some(h) = h {
            spans.push((s, source.len(), h));
        }
    }
    for (tag, key, label) in [
        ("rect", "data-role", "waterfall bar"),
        ("line", "data-carry", "waterfall carry"),
    ] {
        for c in re(&format!(r"(?i)<{tag}\b([^>]*?)/?>")).captures_iter(source) {
            let a = attrs(&c[1], false);
            if !a.contains_key(key) {
                continue;
            }
            let how = carrier(&a).or_else(|| {
                spans
                    .iter()
                    .find(|(s, e, _)| {
                        *s <= c.get(0).unwrap().start() && c.get(0).unwrap().start() <= *e
                    })
                    .map(|(_, _, h)| format!("ancestor {h}"))
            });
            if let Some(h) = how {
                errors.push(format!("{label} carries {h}; bake the movement into its coordinates so the verifier checks what the browser draws"));
            }
        }
    }
    for c in re(r"(?is)<style\b[^>]*>(.*?)</style>").captures_iter(source) {
        if let Some(c)=re(r"(?i)(?:^|[{;}\n])\s*(?:-(?:webkit|moz|ms|o)-)?(?P<prop>transform|translate|rotate|scale|x|y|offset(?:-(?:path|distance|position|anchor|rotate))?)\s*:").captures(&c[1]){errors.push(format!("CSS {} declaration can move verified waterfall geometry; bake the movement into the coordinates instead",repr(&c["prop"].to_lowercase())));}
    }
}
pub(super) fn check(source: &str) -> Vec<String> {
    let mut e = vec![];
    let mut bars = vec![];
    for c in re(r"(?i)<rect\b([^>]*?)/?>").captures_iter(source) {
        let a = attrs(&c[1], false);
        let Some(role) = a.get("data-role") else {
            continue;
        };
        if !["total", "delta", "subtotal"].contains(&role.as_str()) {
            e.push(format!(
                "bar {} declares unknown data-role {}",
                bars.len() + 1,
                repr(role)
            ));
            continue;
        }
        let name = a
            .get("data-name")
            .cloned()
            .unwrap_or(format!("#{}", bars.len() + 1));
        let raw = a.get("data-value").map(String::as_str).unwrap_or("");
        let (v, sign) = signed(raw);
        let Some(v) = v else {
            e.push(format!(
                "{}: data-value {} is not a number",
                repr(&name),
                repr(raw)
            ));
            continue;
        };
        if role == "delta" && !sign {
            e.push(format!(
                "{}: a delta must declare an explicit sign in data-value; got {}",
                repr(&name),
                repr(raw)
            ));
        }
        let geo: Option<Vec<f64>> = ["x", "y", "width", "height"]
            .iter()
            .map(|k| number(a.get(*k).map(String::as_str).unwrap_or("")))
            .collect();
        let Some(vs) = geo else {
            e.push(format!(
                "{}: bar rect is missing numeric x/y/width/height",
                repr(&name)
            ));
            continue;
        };
        let (x, y, w, h) = (vs[0], vs[1], vs[2], vs[3]);
        if w <= 0.0 || h <= 0.0 || !(x + w).is_finite() || !(y + h).is_finite() {
            e.push(format!(
                "{}: bar geometry must have finite edges and positive dimensions",
                repr(&name)
            ));
            continue;
        }
        bars.push(Bar {
            role: role.clone(),
            v,
            name,
            x,
            y,
            w,
            h,
            fill: a.get("fill").cloned().unwrap_or_default(),
            stroke: a.get("stroke").cloned().unwrap_or_default(),
            i: bars.len(),
        });
    }
    if bars.is_empty() {
        e.push(
            "no bars declare data-role/data-value; the waterfall data contract is missing".into(),
        );
        return e;
    }
    if bars.len() < 3 {
        e.push(format!(
            "a waterfall needs a start total, at least one delta, and an end total; found {} bars",
            bars.len()
        ));
        return e;
    }
    if bars.len() > 8 {
        e.push(format!(
            "waterfall exceeds the budget of 8 bars: found {}",
            bars.len()
        ));
    }
    if bars[0].role != "total" {
        e.push(format!(
            "the first bar must be the start total; {} declares {}",
            bars[0].label(),
            repr(&bars[0].role)
        ));
        return e;
    }
    if bars.last().unwrap().role != "total" {
        let b = bars.last().unwrap();
        e.push(format!(
            "the last bar must be the end total; {} declares {}",
            b.label(),
            repr(&b.role)
        ));
        return e;
    }
    let interior = &bars[1..bars.len() - 1];
    for b in interior {
        if b.role == "total" {
            e.push(format!(
                "{}: an interior resting point is a subtotal, not a total",
                b.label()
            ));
            return e;
        }
    }
    let subtotals = interior.iter().filter(|b| b.role == "subtotal").count();
    if subtotals > 1 {
        e.push(format!(
            "a walk that needs {subtotals} subtotals is two walks; the budget allows 1"
        ));
    }
    if !interior.iter().any(|b| b.role == "delta") {
        e.push("a waterfall with no delta bars is a bar chart wearing carries".into());
        return e;
    }
    for b in &bars {
        if b.role != "delta" && b.value() <= 0.0 {
            e.push(format!(
                "{}: a {} of {} has no anchored height on this grammar; totals must be positive",
                b.label(),
                b.role,
                g(b.value())
            ));
            return e;
        }
        if b.role == "delta" && b.v.is_zero() {
            e.push(format!(
                "{}: a zero delta is dropped, never drawn",
                b.label()
            ));
        }
    }
    transforms(source, &mut e);
    let mut running = bars[0].v.clone();
    let mut levels = vec![(BigRational::zero(), running.clone())];
    let mut conserved = true;
    for b in &bars[1..] {
        if b.role == "delta" {
            let before = running.clone();
            running += &b.v;
            if !running.to_f64().is_some_and(f64::is_finite) {
                e.push(format!(
                    "{}: the running total must remain finite",
                    b.label()
                ));
                return e;
            }
            levels.push((before, running.clone()));
            if running < BigRational::zero() {
                e.push(format!("{}: the running total falls to {}; this grammar anchors totals at a zero floor and cannot draw a negative walk",b.label(),g(running.to_f64().unwrap())));
                conserved = false;
            }
        } else {
            if running != b.v {
                e.push(format!(
                    "{}: declares {} but the walk arrives at {}; the running total must conserve",
                    b.label(),
                    g(b.value()),
                    g(running.to_f64().unwrap())
                ));
                conserved = false;
            }
            levels.push((running.clone(), running.clone()));
            running = b.v.clone();
        }
    }
    if !conserved {
        return e;
    }
    let baseline = bars[0].bottom();
    let scale = bars[0].h / bars[0].value();
    let mut fitted = true;
    for (b, (before, after)) in bars.iter().zip(&levels) {
        let (lo, hi) = if b.role == "delta" {
            (
                before.clone().min(after.clone()).to_f64().unwrap(),
                before.clone().max(after.clone()).to_f64().unwrap(),
            )
        } else {
            (0.0, b.value())
        };
        let top = baseline - scale * hi;
        let bottom = baseline - scale * lo;
        if scale <= 0.0 || !scale.is_finite() || !top.is_finite() || !bottom.is_finite() {
            e.push(format!(
                "{}: shared scale and derived geometry must be finite and nonzero",
                b.label()
            ));
            fitted = false;
            break;
        }
        if (b.y - top).abs() > 0.75 {
            e.push(format!(
                "{}: top edge drawn at y={} but the shared scale puts the {} level at y={top:.1}",
                b.label(),
                g(b.y),
                g(hi)
            ));
        }
        if (b.bottom() - bottom).abs() > 0.75 {
            e.push(format!("{}: bottom edge drawn at y={} but the shared scale puts the {} level at y={bottom:.1}",b.label(),g(b.bottom()),g(lo)));
        }
    }
    if fitted {
        let mut carries = vec![];
        for c in re(r"(?i)<line\b([^>]*?)/?>").captures_iter(source) {
            let a = attrs(&c[1], false);
            let Some(raw) = a.get("data-carry") else {
                continue;
            };
            let v = exact(raw);
            let geo: Option<Vec<f64>> = ["x1", "y1", "x2", "y2"]
                .iter()
                .map(|k| number(a.get(*k).map(String::as_str).unwrap_or("")))
                .collect();
            let (Some(v), Some(cs)) = (v, geo) else {
                e.push(format!(
                    "carry {}: non-numeric data-carry or coordinates",
                    repr(raw)
                ));
                continue;
            };
            if (cs[1] - cs[3]).abs() > 1e-9 {
                e.push(format!(
                    "carry {}: a carry is horizontal; drawn from y={} to y={}",
                    repr(raw),
                    g(cs[1]),
                    g(cs[3])
                ));
                continue;
            }
            carries.push((cs[0].min(cs[2]), cs[0].max(cs[2]), cs[1], v, raw.clone()));
        }
        for (i, pair) in bars.windows(2).enumerate() {
            let (l, r) = (&pair[0], &pair[1]);
            let matches: Vec<_> = carries
                .iter()
                .filter(|c| {
                    c.0 <= l.right() + 2.0 && c.1 >= r.x - 2.0 && c.0 >= l.x && c.1 <= r.right()
                })
                .collect();
            let label = format!("gap between {} and {}", repr(&l.name), repr(&r.name));
            if matches.is_empty() {
                e.push(format!(
                    "{label}: no carry spans it; the running total is not conserved across the gap"
                ));
                continue;
            }
            if matches.len() > 1 {
                e.push(format!(
                    "{label}: {} carries cross one gap; a gap has one running total",
                    matches.len()
                ));
                continue;
            }
            let c = matches[0];
            let level = &levels[i].1;
            if c.3 != *level {
                e.push(format!(
                    "{label}: carry declares {} but the running total between these bars is {}",
                    c.4,
                    g(level.to_f64().unwrap())
                ));
            }
            let y = baseline - scale * level.to_f64().unwrap();
            if (c.2 - y).abs() > 0.75 {
                e.push(format!(
                    "{label}: carry drawn at y={} but the {} level sits at y={y:.1}",
                    g(c.2),
                    g(level.to_f64().unwrap())
                ));
            }
        }
    }
    for b in &bars {
        let mut hit = false;
        for c in re(r"(?is)<text\b([^>]*)>(.*?)</text>").captures_iter(source) {
            let a = attrs(&c[1], false);
            if ["style", "display", "visibility", "opacity", "fill-opacity"]
                .iter()
                .any(|k| a.contains_key(*k))
            {
                continue;
            }
            let (Some(x), Some(y)) = (
                a.get("x").and_then(|s| number(s)),
                a.get("y").and_then(|s| number(s)),
            ) else {
                continue;
            };
            if a.get("text-anchor").map(String::as_str) != Some("middle") {
                continue;
            }
            let expected = if b.role == "delta" && b.value() < 0.0 {
                b.bottom() + 12.0
            } else {
                b.y - 8.0
            };
            let fs = a
                .get("font-size")
                .and_then(|s| number(s))
                .filter(|n| *n != 0.0)
                .unwrap_or(8.0);
            let below =
                b.role == "delta" && b.value() < 0.0 && (y - (b.bottom() + 8.0 + fs)).abs() <= 0.75;
            if (x - (b.x + b.w / 2.0)).abs() > 0.75 || ((y - expected).abs() > 0.75 && !below) {
                continue;
            }
            let (v, sign) = signed(&plain(&c[2]));
            if v.as_ref() == Some(&b.v) && (sign || b.role != "delta") {
                hit = true;
            }
        }
        if !hit {
            let value = if b.role == "delta" && b.value() >= 0.0 {
                format!("+{}", g(b.value()))
            } else {
                g(b.value())
            };
            e.push(format!(
                "{}: no printed label states its value {value}{}",
                b.label(),
                if b.role == "delta" {
                    " with an explicit sign"
                } else {
                    ""
                }
            ));
        }
    }
    let focal: Vec<_> = bars
        .iter()
        .filter(|b| {
            ["#bf4520", "#f08a59", "var(--ms-ig-1)"].contains(&b.stroke.to_lowercase().as_str())
        })
        .map(|b| b.i)
        .collect();
    if focal.len() > 1 {
        e.push(format!(
            "the accent focal treatment is editorial and marks at most one bar; found {}",
            focal
                .iter()
                .map(|i| bars[*i].label())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let paper = re(r"--color-paper\s*:\s*(#[0-9a-fA-F]{6})")
        .captures(source)
        .map(|c| c[1].to_lowercase());
    let treatment = match paper.as_deref() {
        Some("#2d3142") => Some(("rgba(191,192,192,0.15)", "#bfc0c0")),
        Some("#f5f5f5") => Some(("rgba(79,93,117,0.15)", "#4f5d75")),
        _ => None,
    };
    let mut rises = std::collections::BTreeSet::new();
    let mut falls = std::collections::BTreeSet::new();
    for b in &bars {
        if b.role != "delta" || focal.contains(&b.i) {
            continue;
        }
        if let Some((tint, stroke)) = treatment {
            let fill = if b.value() > 0.0 {
                tint
            } else {
                paper.as_deref().unwrap()
            };
            if re(r"\s+").replace_all(&b.fill.to_lowercase(), "") != fill
                || b.stroke.to_lowercase() != stroke
            {
                e.push(format!("{}: increases require the muted tint and decreases require hollow paper, both over the muted stroke",b.label()));
            }
        }
        if b.value() > 0.0 {
            rises.insert(b.fill.clone());
        } else if b.value() < 0.0 {
            falls.insert(b.fill.clone());
        }
    }
    for (label, set) in [("increases", &rises), ("decreases", &falls)] {
        if set.len() > 1 {
            e.push(format!(
                "{label} must share one fill; found [{}]",
                set.iter().map(|s| repr(s)).collect::<Vec<_>>().join(", ")
            ));
        }
    }
    if rises.len() == 1 && rises == falls {
        e.push("increases and decreases share the same fill; sign must survive greyscale, so the two directions need distinct fill weights".into());
    }
    e
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_decimal_conservation() {
        assert_eq!(
            exact("0.1").unwrap() + exact("0.2").unwrap(),
            exact("0.3").unwrap()
        );
        assert!(exact("1e-99999").is_none());
    }
    #[test]
    fn signed_unicode() {
        assert_eq!(signed("−2.5").0, exact("-2.5"));
    }
}
