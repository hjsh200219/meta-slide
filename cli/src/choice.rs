use anyhow::{Result, bail};
use regex::Regex;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;

mod judging;
mod outline;
mod picking;
mod synopsis;
#[cfg(test)]
mod tests;
pub use outline::{beat_issues, check_outline, map_layouts, parse_outline};
#[cfg(test)]
use synopsis::{pick_synopsis, script_excerpt, synopsis_skeleton};

type MapList = indexmap::IndexMap<String, Vec<Value>>;
fn strv(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn array(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}
fn object(v: &Value) -> &Map<String, Value> {
    v.as_object().expect("object")
}
fn uint(v: &Value) -> usize {
    v.as_u64().unwrap_or(0) as usize
}
fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}
fn truth(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        Value::Number(n) => n.as_f64() != Some(0.0),
    }
}
fn display(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        _ => v.to_string(),
    }
}
fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
fn round3(v: f64) -> f64 {
    crate::round(v, 3)
}
fn join(v: &Value, sep: &str) -> String {
    array(v).iter().map(display).collect::<Vec<_>>().join(sep)
}
fn has(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}
fn fallback<'a>(v: &'a Value, key: &str, default: &'a str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or(default)
}
fn first_truth<'a>(a: &'a Value, b: &'a Value) -> &'a Value {
    if truth(a) { a } else { b }
}
fn error(e: &anyhow::Error, n: usize) -> String {
    let text = e.to_string();
    for class in [
        "JevError",
        "RuntimeError",
        "ValueError",
        "IndexError",
        "KeyError",
        "TypeError",
    ] {
        if let Some(message) = text.strip_prefix(&format!("{class}: ")) {
            return format!("{class}: {}", cut(message, n));
        }
    }
    format!("JevError: {}", cut(&text, n))
}
fn read_arg(s: &str) -> Result<String> {
    if s == "-" {
        use std::io::Read;
        let mut v = String::new();
        std::io::stdin().read_to_string(&mut v)?;
        Ok(v)
    } else if Path::new(s).is_file() {
        crate::read(Path::new(s))
    } else {
        Ok(s.into())
    }
}
fn py_whitespace(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}')
}
fn py_trim(s: &str) -> &str {
    s.trim_matches(py_whitespace)
}
fn py_lines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if matches!(
            c,
            '\n' | '\r'
                | '\u{b}'
                | '\u{c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        ) {
            out.push(&s[start..i]);
            start = i + c.len_utf8();
            if c == '\r' && chars.peek().is_some_and(|(_, c)| *c == '\n') {
                let (i, c) = chars.next().unwrap();
                start = i + c.len_utf8();
            }
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}
fn parse_front_matter(text: &str) -> (Value, usize) {
    let re = Regex::new(r"(?s)^[\s\x1c-\x1f]*---\n(.*?)\n---\n").unwrap();
    let mut m = Map::new();
    let mut end = 0;
    if let Some(c) = re.captures(text) {
        end = c.get(0).unwrap().end();
        for l in py_lines(&c[1]) {
            if let Some((k, v)) = l.split_once(':') {
                m.insert(py_trim(k).into(), json!(py_trim(v)));
            }
        }
    }
    (Value::Object(m), end)
}
fn syn_knobs(s: Option<&Value>) -> Value {
    let mut k = json!({"max_headline_chars":42,"max_bullets":5,"max_body_chars":260,"summary":"end","summary_words":"","ig_min":0.6,"image_ratio_min":0});
    if let Some(knobs) = s.and_then(|s| s["knobs"].as_object()) {
        object_mut(&mut k).extend(knobs.clone());
    }
    k
}
fn object_mut(v: &mut Value) -> &mut Map<String, Value> {
    v.as_object_mut().expect("object")
}
fn history_at(path: Option<&str>) -> Result<Vec<Value>> {
    if let Some(p) = path.filter(|s| !s.is_empty()) {
        if !Path::new(p).exists() {
            return Ok(vec![]);
        }
        Ok(crate::read(Path::new(p))?
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect())
    } else {
        crate::history()
    }
}
fn series_hit<'a>(series: Option<&str>, history: &'a [Value]) -> Option<&'a Value> {
    series
        .filter(|s| !s.is_empty())
        .and_then(|series| history.iter().rev().find(|h| h["series"] == series))
}

trait Jev: Sync {
    fn ask(&self, state: &Value, questions: &Value, timeout: u64) -> Result<Value>;
    fn choice_of(&self, ans: &Value, key: &str) -> (Option<String>, f64) {
        meta_common::jev::choice_of(ans, key)
    }
    fn noul_of(&self, ans: &Value, key: &str) -> Option<f64> {
        meta_common::jev::noul_of(ans, key)
    }
}
struct RealJev;
impl Jev for RealJev {
    fn ask(&self, state: &Value, questions: &Value, timeout: u64) -> Result<Value> {
        meta_common::jev::ask(state, questions, timeout)
    }
}
fn choice(ins: &str, criteria: Value) -> Value {
    meta_common::jev::choice(ins, criteria)
}
fn noul(ins: &str) -> Value {
    meta_common::jev::noul(ins)
}
fn ranked(probabilities: &Value) -> Vec<(String, f64)> {
    let mut rows = probabilities
        .as_object()
        .map(|o| {
            o.iter()
                .map(|(k, v)| (k.clone(), number(v)))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
    rows
}

pub fn synopsis(args: &[String]) -> Result<()> {
    synopsis::command(args)
}
pub fn pick(args: &[String]) -> Result<()> {
    picking::command(args)
}
pub fn outline(args: &[String]) -> Result<()> {
    judging::command(args)
}
