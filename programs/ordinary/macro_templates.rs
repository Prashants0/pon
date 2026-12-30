//! Text templates and `impl Trait` helpers; macros in expressions, patterns, types and statements.
use std::borrow::Cow;
use std::collections::BTreeMap;

macro_rules! str_map { ($($k:ident = $v:expr),* $(,)?) => { BTreeMap::from([$((stringify!($k), Cow::from($v))),*]) }; }
macro_rules! vowel { () => { 'a' | 'e' | 'i' | 'o' | 'u' | 'A' | 'E' | 'I' | 'O' | 'U' }; }
macro_rules! Texts { ($l:lifetime) => { BTreeMap<&$l str, Cow<$l, str>> }; }
macro_rules! unwrap_or { ($e:expr, $($other:tt)+) => { match $e { Some(x) => x, None => $($other)+ } }; }
macro_rules! let_words { ($($name:ident),+ = $text:expr) => { let mut words = $text.split(' '); $(let $name = words.next().unwrap_or("-");)+ }; }

#[derive(Debug, PartialEq)]
enum Part<'a> { Text(&'a str), Value { name: &'a str, filters: Vec<&'a str> } }

fn split(s: &str) -> Result<Vec<Part<'_>>, String> {
    let mut parts = vec![];
    let mut rest = s;
    loop {
        let open = unwrap_or!(rest.find("{{"), break);
        if open > 0 { parts.push(Part::Text(&rest[..open])); }
        let close = unwrap_or!(rest[open..].find("}}"), return Err(format!("`{{{{` at {} has no end", s.len() - rest.len() + open)));
        let mut inside = rest[open + 2..open + close].split('|').map(str::trim);
        parts.push(Part::Value { name: inside.next().unwrap_or(""), filters: inside.collect() });
        rest = &rest[open + close + 2..];
    }
    if !rest.is_empty() { parts.push(Part::Text(rest)); }
    Ok(parts)
}

macro_rules! filters {
    ($($name:literal => |$s:ident| $e:expr),* $(,)?) => {
        fn filter<'a>(name: &str, $($s)?s: Cow<'a, str>) -> Result<Cow<'a, str>, String> { unimplemented!("{name}{s}") }
    };
}
#[cfg(any())]
filters! { "x" => |s| s }

macro_rules! filter_table {
    ($($name:literal => $f:expr),* $(,)?) => {
        fn known() -> Vec<(&'static str, fn(&str) -> String)> { vec![$(($name, $f)),*] }
    };
}
filter_table! {
    "upper" => |s| s.to_uppercase(),
    "title" => |s| {
        let mut c = s.chars();
        c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
    },
    "vowels" => |s| s.chars().filter(|c| matches!(c, vowel!())).collect(),
    "len" => |s| s.len().to_string(),
    "quote" => |s| format!("{s:?}"),
}

fn render<'a>(template: &'a str, values: &Texts!('a)) -> Result<String, String> {
    let mut out = String::new();
    for part in split(template)? {
        match part {
            Part::Text(t) => out += t,
            Part::Value { name, filters } => {
                let mut v = values.get(name).cloned().ok_or_else(|| format!("no value for {name:?}"))?;
                for f in filters {
                    let f = known().iter().find(|x| x.0 == f).ok_or(format!("no filter {f}"))?.1;
                    v = Cow::Owned(f(&v));
                }
                out.push_str(&v);
            }
        }
    }
    Ok(out)
}

fn kinds(s: &str) -> impl Iterator<Item = (bool, usize)> + '_ {
    let is = |c: char| if let vowel!() = c { true } else { false };
    let mut chars = s.chars().peekable();
    std::iter::from_fn(move || {
        let first = is(chars.next()?);
        let mut n = 1;
        while chars.next_if(|&c| is(c) == first).is_some() { n += 1; }
        Some((first, n))
    })
}

fn main() {
    let values: Texts!('static) = str_map! { name = "ann", place = String::from("köln"), empty = "", };
    for t in [
        "hello {{name|title}} from {{ place | upper | quote }}!", "{{empty}}{{empty|len}}", "{{name", "a {{ nobody }}", "{{name|sing}}", "none",
        "{{name|vowels}}{{name}}",
    ] {
        match render(t, &values) { Ok(s) => println!("{s}"), Err(e) => println!("error: {e}") }
    }
    println!("{:?}", split("a{{b|c}}"));
    println!("{:?}", kinds("beautiful Oak").collect::<Vec<_>>());
    let_words!(first, second, third = "one two");
    println!("{first} {second} {third}");
    let n = unwrap_or!(first.find('n'), 9) + unwrap_or!(second.find('x'), { 4 });
    println!("{n}");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn whole() { assert_eq!(split("ab"), Ok(vec![Part::Text("ab")])); }
    #[test] fn values() { let v = str_map!(a = "1"); assert_eq!(render("{{a}}{{a}}", &v).as_deref(), Ok("11")); }
    #[test] fn open() { assert!(render("x{{", &str_map!()).is_err_and(|e| e.contains("at 1 has"))); }
}
