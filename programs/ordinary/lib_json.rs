use std::collections::BTreeMap;
use std::fmt::{self, Write};
use std::ops::Index;

#[derive(Debug, Clone, PartialEq, Default)]
enum Json { #[default] Null, Bool(bool), Number(f64), Text(String), Array(Vec<Json>), Object(BTreeMap<String, Json>) }
use Json::*;

#[derive(Debug, Clone, PartialEq)]
struct Bad { line: usize, col: usize, kind: Kind }
#[derive(Debug, Clone, PartialEq)]
enum Kind { End, Unexpected(char), Number(String), Escape(char), Deep }
impl fmt::Display for Bad { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "{}:{}: ", self.line, self.col)?; match &self.kind { Kind::End => f.write_str("text ends too early"), Kind::Unexpected(c) => write!(f, "unexpected {:?}", c), Kind::Number(n) => write!(f, "{n} is no number"), Kind::Escape(c) => write!(f, "unknown escape \\{c}"), Kind::Deep => f.write_str("too deep") } } }
impl std::error::Error for Bad {}

struct Reader<'t> { text: &'t [u8], at: usize, deep: u8 }
impl<'t> Reader<'t> {
    fn bad<T>(&self, kind: Kind) -> Result<T, Bad> { let before = &self.text[..self.at.min(self.text.len())]; Err(Bad { line: before.iter().filter(|&&b| b == b'\n').count() + 1, col: before.iter().rev().take_while(|&&b| b != b'\n').count() + 1, kind }) }
    fn unexpected<T>(&self) -> Result<T, Bad> { match self.text[self.at.min(self.text.len())..].utf8_chunks().next().and_then(|c| c.valid().chars().next()) { Some(c) => self.bad(Kind::Unexpected(c)), None => self.bad(Kind::End) } }
    fn space(&mut self) { while self.text.get(self.at).is_some_and(u8::is_ascii_whitespace) { self.at += 1 } }
    fn eat(&mut self, b: u8) -> bool { self.space(); let is = self.text.get(self.at) == Some(&b); self.at += is as usize; is }
    fn word(&mut self, w: &str, v: Json) -> Result<Json, Bad> { if self.text[self.at..].starts_with(w.as_bytes()) { self.at += w.len(); Ok(v) } else { self.unexpected() } }
    fn value(&mut self) -> Result<Json, Bad> {
        self.space();
        self.deep += 1;
        if self.deep > 20 { return self.bad(Kind::Deep) }
        let v = match self.text.get(self.at) {
            Some(b'n') => self.word("null", Null), Some(b't') => self.word("true", Bool(true)), Some(b'f') => self.word("false", Bool(false)),
            Some(b'"') => self.string().map(Text),
            Some(b'-' | b'0'..=b'9') => {
                let len = self.text[self.at..].iter().position(|b| !matches!(b, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')).unwrap_or(self.text.len() - self.at);
                let s = std::str::from_utf8(&self.text[self.at..self.at + len]).unwrap();
                match s.parse() { Ok(n) => { self.at += len; Ok(Number(n)) } Err(_) => self.bad(Kind::Number(s.to_string())) }
            }
            Some(b'[') => {
                self.at += 1;
                let mut all = vec![];
                if !self.eat(b']') { loop { all.push(self.value()?); if self.eat(b']') { break } if !self.eat(b',') { return self.unexpected() } } }
                Ok(Array(all))
            }
            Some(b'{') => {
                self.at += 1;
                let mut all = BTreeMap::new();
                while !self.eat(b'}') {
                    if !all.is_empty() && !self.eat(b',') { return self.unexpected() }
                    self.space();
                    let k = self.string()?;
                    if !self.eat(b':') { return self.unexpected() }
                    all.insert(k, self.value()?);
                }
                Ok(Object(all))
            }
            _ => self.unexpected(),
        }?;
        self.deep -= 1;
        Ok(v)
    }
    fn string(&mut self) -> Result<String, Bad> {
        if self.text.get(self.at) != Some(&b'"') { return self.unexpected() }
        self.at += 1;
        let mut out = vec![];
        loop {
            let Some(&b) = self.text.get(self.at) else { return self.bad(Kind::End) };
            self.at += 1;
            match b {
                b'"' => return Ok(String::from_utf8(out).expect("the text was valid")),
                b'\\' => {
                    let Some(&e) = self.text.get(self.at) else { return self.bad(Kind::End) };
                    self.at += 1;
                    out.push(match e { b'n' => b'\n', b't' => b'\t', b'"' | b'\\' | b'/' => e, b'u' => {
                        let code = self.text.get(self.at..self.at + 4).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u32::from_str_radix(h, 16).ok());
                        let Some(c) = code.and_then(char::from_u32) else { return self.bad(Kind::Escape('u')) };
                        self.at += 4;
                        out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                        continue
                    } _ => return self.bad(Kind::Escape(e as char)) });
                }
                b => out.push(b),
            }
        }
    }
}
impl std::str::FromStr for Json { type Err = Bad; fn from_str(s: &str) -> Result<Json, Bad> { let mut r = Reader { text: s.as_bytes(), at: 0, deep: 0 }; let v = r.value()?; r.space(); if r.at < s.len() { r.unexpected() } else { Ok(v) } } }
impl Json {
    fn write(&self, out: &mut dyn Write, indent: Option<usize>, level: usize) -> fmt::Result {
        let line = |out: &mut dyn Write, level: usize| match indent { Some(n) => write!(out, "\n{:1$}", "", n * level), None => Ok(()) };
        match self {
            Null => out.write_str("null"), Bool(b) => write!(out, "{b}"), Number(n) => write!(out, "{n}"), Text(s) => quote(s, out),
            Array(a) if a.is_empty() => out.write_str("[]"),
            Array(a) => { out.write_char('[')?; for (i, v) in a.iter().enumerate() { if i > 0 { out.write_char(',')? } line(out, level + 1)?; v.write(out, indent, level + 1)? } line(out, level)?; out.write_char(']') }
            Object(o) => { out.write_char('{')?; let mut first = true; for (k, v) in o { if !std::mem::take(&mut first) { out.write_char(',')? } line(out, level + 1)?; quote(k, out)?; out.write_str(if indent.is_some() { ": " } else { ":" })?; v.write(out, indent, level + 1)? } if !first { line(out, level)? } out.write_char('}') }
        }
    }
    fn at(&self, path: &str) -> Option<&Json> { path.split('.').filter(|p| !p.is_empty()).try_fold(self, |v, p| match v { Object(o) => o.get(p), Array(a) => a.get(p.parse::<usize>().ok()?), _ => None }) }
    fn depth(&self) -> usize { match self { Array(a) => 1 + a.iter().map(Json::depth).max().unwrap_or(0), Object(o) => 1 + o.values().map(|v| v.depth()).max().unwrap_or_default(), _ => 0 } }
    fn each<'j>(&'j self, f: &mut impl FnMut(&'j Json)) { f(self); match self { Array(a) => a.iter().for_each(|v| v.each(f)), Object(o) => o.values().for_each(|v| v.each(f)), _ => () } }
    fn merge(&mut self, other: Json) { match (self, other) { (Object(a), Object(b)) => for (k, v) in b { a.entry(k).or_default().merge(v) }, (Array(a), Array(mut b)) => a.append(&mut b), (a, b) => *a = b } }
}
fn quote(s: &str, out: &mut dyn Write) -> fmt::Result { out.write_char('"')?; for c in s.chars() { match c { '"' | '\\' => write!(out, "\\{c}")?, '\n' => out.write_str("\\n")?, c if c.is_control() => write!(out, "\\u{:04x}", c as u32)?, c => out.write_char(c)? } } out.write_char('"') }
impl fmt::Display for Json { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { let indent = f.alternate().then(|| f.width().unwrap_or(2)); self.write(f, indent, 0) } }
impl Index<&str> for Json { type Output = Json; fn index(&self, k: &str) -> &Json {  match self { Object(o) => o.get(k).unwrap_or(&Null), _ => &Null } } }
impl<T: Into<Json>> From<Vec<T>> for Json { fn from(v: Vec<T>) -> Json { Array(v.into_iter().map(T::into).collect()) } }
impl From<f64> for Json { fn from(n: f64) -> Json { Number(n) } }
impl From<&str> for Json { fn from(s: &str) -> Json { Text(s.to_owned()) } }
impl<K: Into<String>, V: Into<Json>, const N: usize> From<[(K, V); N]> for Json { fn from(a: [(K, V); N]) -> Json { Object(a.map(|(k, v)| (k.into(), v.into())).into()) } }

fn main() -> Result<(), Bad> {
    let text = r#" { "name": "Tovi \"x\"", "tags": ["a", "b\u00e9\n", []], "size": -12.50e1, "deep": {"on": true, "off": false, "none": null, "list": [1, 2, {"k": 3}]}, "empty": {} } "#;
    let mut j: Json = text.parse()?;
    println!("{j}\n{j:#}");
    println!("{:?} {:?} {:?}", j.at("deep.list.2.k"), j.at("tags.9"), j["deep"]["on"]);
    println!("{} {}", j.depth(), j == j.to_string().parse()? && j == format!("{j:#4}").parse()?);
    let mut sum = 0.0; let mut longest = ""; j.each(&mut |v| match v { Number(n) => sum += n, Text(s) if s.len() > longest.len() => longest = s, _ => {} }); println!("{sum} {longest:?}");
    j.merge(Json::from([("tags", Json::from(vec!["c"])), ("size", 1.5.into()), ("deep", [("on", vec![1.0, 2.0])].into())]));
    println!("{j}");
    for bad in ["", "[1, 2", "{\"a\" 1}", "[1,]", "\"\\q\"", "-", "nul", "[1]\n  x", "\"\\ud800\"", &"[".repeat(30), "{\"é\": é}"] { println!("{}", bad.parse::<Json>().unwrap_err()); }
    Ok(())
}
