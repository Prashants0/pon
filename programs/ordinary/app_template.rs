//! A text template engine with loops, conditions and filters.
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::{self, Write};

#[derive(Debug, Clone, PartialEq)]
pub enum Value { Text(Cow<'static, str>), Number(i64), Flag(bool), List(Vec<Value>), Map(HashMap<&'static str, Value>) }
macro_rules! from { ($($t:ty => $v:ident $f:expr),* $(,)?) => { $(impl From<$t> for Value { fn from(x: $t) -> Value { Value::$v($f(x)) } })* } }
from! { &'static str => Text Cow::Borrowed, String => Text Cow::Owned, i64 => Number i64::from, bool => Flag |b| b, Vec<Value> => List |v| v }
impl<const N: usize> From<[(&'static str, Value); N]> for Value { fn from(a: [(&'static str, Value); N]) -> Self { Value::Map(a.into()) } }
impl Value {
    fn truth(&self) -> bool { match self { Value::Text(t) => !t.is_empty(), Value::Number(n) => *n != 0, Value::Flag(b) => *b, Value::List(l) => !l.is_empty(), Value::Map(m) => !m.is_empty() } }
}
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Text(t) => t.fmt(f), Value::Number(n) => n.fmt(f), Value::Flag(b) => b.fmt(f),
            Value::List(l) => { for (i, v) in l.iter().enumerate() { if i > 0 { f.write_str(", ")?; } v.fmt(f)?; } Ok(()) }
            Value::Map(m) => write!(f, "<{} entries>", m.len()),
        }
    }
}

#[derive(Debug, PartialEq)]
enum Part<'t> { Text(&'t str), Print { path: Vec<&'t str>, filters: Vec<&'t str> }, Each { name: &'t str, path: Vec<&'t str>, body: Vec<Part<'t>> }, If { path: Vec<&'t str>, negate: bool, yes: Vec<Part<'t>>, no: Vec<Part<'t>> } }

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum TemplateError { Unclosed(usize), Unexpected(String), Missing(String), Filter(String), NotAList(String), Format }
impl From<fmt::Error> for TemplateError { fn from(_: fmt::Error) -> Self { TemplateError::Format } }

pub struct Template<'t> { parts: Vec<Part<'t>> }

fn dots(s: &str) -> Vec<&str> { s.trim().split('.').collect() }

impl<'t> Template<'t> {
    pub fn parse(src: &'t str) -> Result<Self, TemplateError> {
        let mut rest = src;
        let (parts, end) = Self::block(src, &mut rest)?;
        match end { None => Ok(Template { parts }), Some(tag) => Err(TemplateError::Unexpected(tag.to_string())) }
    }
    fn block(src: &'t str, rest: &mut &'t str) -> Result<(Vec<Part<'t>>, Option<&'t str>), TemplateError> {
        let mut parts = Vec::new();
        while let Some(open) = rest.find("{{") {
            if open > 0 { parts.push(Part::Text(&rest[..open])); }
            let after = &rest[open + 2..];
            let close = after.find("}}").ok_or_else(|| TemplateError::Unclosed(src.len() - after.len() - 2))?;
            let tag = after[..close].trim();
            *rest = &after[close + 2..];
            let words: Vec<&'t str> = tag.split_whitespace().collect();
            match *words {
                ["for", name, "in", path] => {
                    let (body, end) = Self::block(src, rest)?;
                    if end != Some("end") { return Err(TemplateError::Unexpected(end.unwrap_or("the end of the text").to_string())) }
                    parts.push(Part::Each { name, path: dots(path), body });
                }
                ["if", ref cond @ ..] => {
                    let (negate, path) = match cond { ["not", p] => (true, *p), [p] => (false, *p), _ => return Err(TemplateError::Unexpected(tag.into())) };
                    let (yes, mut end) = Self::block(src, rest)?;
                    let mut no = vec![];
                    if end == Some("else") { (no, end) = Self::block(src, rest)?; }
                    if end.is_none() { return Err(TemplateError::Unexpected("the end of the text".into())) }
                    parts.push(Part::If { path: dots(path), negate, yes, no });
                }
                ["end"] | ["else"] => return Ok((parts, Some(tag))),
                [] => return Err(TemplateError::Unexpected("{{}}".into())),
                _ => { let mut it = tag.split('|'); let path = dots(it.next().unwrap()); parts.push(Part::Print { path, filters: it.map(str::trim).collect() }); }
            }
        }
        if !rest.is_empty() { parts.push(Part::Text(std::mem::take(rest))); }
        Ok((parts, None))
    }
    pub fn render(&self, data: &Value) -> Result<String, TemplateError> {
        let mut out = String::new();
        let mut scope = vec![("", data)];
        render(&self.parts, &mut scope, &mut out)?;
        Ok(out)
    }
}

fn find<'v>(path: &[&'v str], scope: &[(&str, &'v Value)]) -> Result<&'v Value, TemplateError> {
    let missing = || TemplateError::Missing(path.join("."));
    let (first, tail) = path.split_first().ok_or_else(missing)?;
    let start = scope.iter().rev().find_map(|&(name, v)| match v { v if name == *first => Some(v), Value::Map(m) if name.is_empty() => m.get(first), _ => None }).ok_or_else(missing)?;
    tail.iter().try_fold(start, |v, key| match v { Value::Map(m) => m.get(key), Value::List(l) => key.parse::<usize>().ok().and_then(|i| l.get(i)), _ => None }).ok_or_else(missing)
}

fn render<'v, 'n: 'v>(parts: &[Part<'n>], scope: &mut Vec<(&'n str, &'v Value)>, out: &mut String) -> Result<(), TemplateError> {
    for part in parts {
        match part {
            Part::Text(t) => out.push_str(t),
            Part::Print { path, filters } => {
                let v = find(path, scope)?;
                let text = filters.iter().try_fold(Cow::from(v.to_string()), |t, f| Ok(match *f {
                    "upper" => t.to_uppercase().into(),
                    "trim" => Cow::Owned(t.trim().to_owned()),
                    "title" => { let mut c = t.chars(); c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default().into() }
                    "count" => match v { Value::List(l) => l.len().to_string().into(), _ => t.chars().count().to_string().into() },
                    "escape" => t.replace('&', "&amp;").replace('<', "&lt;").into(),
                    other => return Err(TemplateError::Filter(other.to_string())),
                }))?;
                write!(out, "{text}")?;
            }
            Part::Each { name, path, body } => {
                let Value::List(items) = find(path, scope)? else { return Err(TemplateError::NotAList(path.join("."))) };
                for item in items { scope.push((name, item)); let r = render(body, scope, out); scope.pop(); r?; }
            }
            Part::If { path, negate, yes, no } => render(if find(path, scope).map_or(false, Value::truth) != *negate { yes } else { no }, scope, out)?,
        }
    }
    Ok(())
}

fn main() {
    let person = |name: &'static str, age: i64, tags: &[&'static str]| Value::from([("name", name.into()), ("age", age.into()), ("tags", tags.iter().map(|t| Value::from(*t)).collect::<Vec<_>>().into())]);
    let data = Value::from([("title", "  people & <friends> ".into()), ("people", vec![person("ann", 31, &["a", "b"]), person("bob", 0, &[])].into()), ("done", true.into()), ("note", String::from("bye").into())]);
    let src = "{{ title | trim | escape | title }} ({{people|count}})\n{{ for p in people }}- {{ p.name | title }}{{ if p.age }}, {{ p.age }}{{ else }}, age unknown{{ end }}{{ for t in p.tags }} #{{ t | upper }}{{ end }}\n{{ end }}{{ if not done }}open{{ end }}{{ people.1.name }} {{ note }}!";
    let t = Template::parse(src).unwrap();
    println!("{} parts\n{}", t.parts.len(), t.render(&data).unwrap());
    for bad in ["a {{ b", "{{ end }}", "{{ for x in people }}", "{{ nobody.x }}", "{{ note | shout }}", "{{ for c in note }}{{ end }}", "{{ }}", "{{ if a b c }}"] {
        println!("{bad:<30} {:?}", Template::parse(bad).and_then(|t| t.render(&data)));
    }
}
