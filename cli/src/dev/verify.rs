use regex::Regex;
use std::collections::BTreeMap;
mod slope;
mod tree;
mod waterfall;
pub(super) fn re(pattern: &str) -> Regex {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<BTreeMap<String, Regex>>> =
        std::sync::OnceLock::new();
    let mut cache = CACHE
        .get_or_init(Default::default)
        .lock()
        .expect("regex cache");
    cache
        .entry(pattern.to_owned())
        .or_insert_with(|| Regex::new(pattern).expect("valid verification pattern"))
        .clone()
}
pub(super) fn plain(body: &str) -> String {
    html_escape::decode_html_entities(&re(r"<[^>]+>").replace_all(body, ""))
        .trim()
        .to_owned()
}
pub(super) fn repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::from(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ if c == quote => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out.push(quote);
    out
}
pub(super) fn g(value: f64) -> String {
    general(value, 6)
}
pub(super) fn general(value: f64, digits: usize) -> String {
    if value.is_nan() {
        return "nan".into();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-inf"
        } else {
            "inf"
        }
        .into();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.into();
    }
    let s = format!("{value:.precision$e}", precision = digits - 1);
    let (a, b) = s.split_once('e').unwrap();
    let exponent = b.parse::<i32>().unwrap();
    if !(-4..digits as i32).contains(&exponent) {
        let mant = a.trim_end_matches('0').trim_end_matches('.');
        let e = b.parse::<i32>().unwrap();
        return format!(
            "{mant}e{}{:02}",
            if e >= 0 { "+" } else { "-" },
            e.unsigned_abs()
        );
    }
    let precision = (digits as i32 - 1 - exponent).max(0) as usize;
    let out = format!("{value:.precision$}");
    if out.contains('.') {
        out.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        out
    }
}
pub(super) fn attrs(raw: &str, both: bool) -> BTreeMap<String, String> {
    let pattern = if both {
        r#"(?s)([\w:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')"#
    } else {
        r#"([\w:-]+)="([^"]*)"#
    };
    re(pattern)
        .captures_iter(raw)
        .map(|c| {
            let key = if both {
                c[1].to_owned()
            } else {
                c[1].to_lowercase()
            };
            let value = c.get(2).or_else(|| c.get(3)).unwrap().as_str();
            (
                key,
                if both {
                    html_escape::decode_html_entities(value).into_owned()
                } else {
                    value.to_owned()
                },
            )
        })
        .collect()
}
pub(super) fn number(raw: &str) -> Option<f64> {
    let raw = raw.trim();
    let clean;
    let raw = if raw.contains('_') {
        if !re(r"^[+-]?(?:[0-9](?:_?[0-9])*(?:\.(?:[0-9](?:_?[0-9])*)?)?|\.[0-9](?:_?[0-9])*)(?:[eE][+-]?[0-9](?:_?[0-9])*)?$").is_match(raw) {return None}
        clean = raw.replace('_', "");
        clean.as_str()
    } else {
        raw
    };
    let n = raw.parse::<f64>().ok()?;
    n.is_finite().then_some(n)
}
pub(super) fn line(source: &str, offset: usize) -> usize {
    source[..offset].bytes().filter(|b| *b == b'\n').count() + 1
}
pub fn check(name: &str, source: &str) -> Vec<String> {
    match name {
        "waterfall" => waterfall::check(source),
        "treemap" => tree::check(source),
        "slopegraph" => slope::check(source),
        _ => vec![],
    }
}
pub(super) fn in_scope(filename: &str, source: &str) -> bool {
    slope::in_scope(filename, source)
}
#[cfg(test)]
mod tests {
    #[test]
    fn python_general_float_format() {
        assert_eq!(super::g(0.00001), "1e-05");
        assert_eq!(super::g(f64::NAN), "nan");
        assert_eq!(super::g(f64::INFINITY), "inf");
        assert_eq!(super::g(999999.5), "1e+06");
        assert_eq!(super::g(0.00009999995), "0.0001");
        assert_eq!(super::general(1000.0, 4), "1000");
        assert_eq!(super::g(-0.0), "-0");
    }
}
