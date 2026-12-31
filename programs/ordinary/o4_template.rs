// A small template engine: `{{ name }}`, filters, `{% if %}` and `{% for %}`, compiled once and rendered many times.
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Text(String),
    Number(i64),
    Flag(bool),
    List(Vec<Value>),
    Map(BTreeMap<String, Value>),
}

impl Value {
    fn truthy(&self) -> bool {
        match self {
            Value::Text(t) => !t.is_empty(),
            Value::Number(n) => *n != 0,
            Value::Flag(b) => *b,
            Value::List(l) => !l.is_empty(),
            Value::Map(m) => !m.is_empty(),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Text(t) => f.write_str(t),
            Value::Number(n) => write!(f, "{n}"),
            Value::Flag(b) => write!(f, "{b}"),
            Value::List(items) => {
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{item}")?;
                }
                Ok(())
            }
            Value::Map(_) => f.write_str("{..}"),
        }
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Value {
        Value::Text(s.to_string())
    }
}
impl From<i64> for Value {
    fn from(n: i64) -> Value {
        Value::Number(n)
    }
}
impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::Flag(b)
    }
}
impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(items: Vec<T>) -> Value {
        Value::List(items.into_iter().map(Into::into).collect())
    }
}
impl<const N: usize> From<[(&str, Value); N]> for Value {
    fn from(pairs: [(&str, Value); N]) -> Value {
        Value::Map(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }
}

#[derive(Debug, PartialEq)]
enum TemplateError {
    Unclosed { line: usize, what: &'static str },
    UnknownTag { line: usize, tag: String },
    Unexpected { line: usize, tag: &'static str },
    UnknownFilter(String),
    Missing(String),
    NotAList(String),
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TemplateError::Unclosed { line, what } => write!(f, "line {line}: `{what}` is not closed"),
            TemplateError::UnknownTag { line, tag } => write!(f, "line {line}: unknown tag `{tag}`"),
            TemplateError::Unexpected { line, tag } => write!(f, "line {line}: `{tag}` without a beginning"),
            TemplateError::UnknownFilter(name) => write!(f, "unknown filter `{name}`"),
            TemplateError::Missing(path) => write!(f, "`{path}` has no value"),
            TemplateError::NotAList(path) => write!(f, "`{path}` is not a list"),
        }
    }
}

#[derive(Debug, PartialEq)]
enum Part<'t> {
    Text(&'t str),
    Print { path: &'t str, filters: Vec<&'t str> },
    If { path: &'t str, negate: bool, then: Vec<Part<'t>>, otherwise: Vec<Part<'t>> },
    For { item: &'t str, list: &'t str, body: Vec<Part<'t>> },
}

struct Template<'t> {
    parts: Vec<Part<'t>>,
}

struct Scope<'v> {
    root: &'v Value,
    locals: Vec<(&'v str, &'v Value)>,
    counters: Vec<usize>,
}

impl<'v> Scope<'v> {
    fn lookup(&self, path: &str) -> Option<&'v Value> {
        let mut names = path.split('.');
        let first = names.next()?;
        let mut value = match self.locals.iter().rev().find(|(name, _)| *name == first) {
            Some((_, v)) => *v,
            None => match self.root {
                Value::Map(m) => m.get(first)?,
                _ => return None,
            },
        };
        for name in names {
            value = match value {
                Value::Map(m) => m.get(name)?,
                Value::List(l) => l.get(name.parse::<usize>().ok()?)?,
                _ => return None,
            };
        }
        Some(value)
    }
}

fn apply(filter: &str, text: String) -> Result<String, TemplateError> {
    let (name, arg) = filter.split_once(':').unwrap_or((filter, ""));
    Ok(match name {
        "upper" => text.to_uppercase(),
        "lower" => text.to_lowercase(),
        "title" => text.split(' ').map(|w| {
            let mut c = w.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
        }).collect::<Vec<_>>().join(" "),
        "len" => text.chars().count().to_string(),
        "pad" => format!("{text:>w$}", w = arg.parse().unwrap_or(0)),
        "escape" => text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"),
        "default" if text.is_empty() => arg.to_string(),
        "default" => text,
        other => return Err(TemplateError::UnknownFilter(other.to_string())),
    })
}

impl<'t> Template<'t> {
    fn compile(source: &'t str) -> Result<Template<'t>, TemplateError> {
        let mut pos = 0;
        let (parts, end) = Self::block(source, &mut pos, &[])?;
        debug_assert!(end.is_none());
        Ok(Template { parts })
    }

    /// Reads parts until one of `until` or the end; returns the tag that ended it.
    fn block(source: &'t str, pos: &mut usize, until: &[&'static str]) -> Result<(Vec<Part<'t>>, Option<&'static str>), TemplateError> {
        let mut parts = Vec::new();
        let line_at = |at: usize| source[..at].matches('\n').count() + 1;
        loop {
            let rest = &source[*pos..];
            let Some(open) = rest.find("{{").into_iter().chain(rest.find("{%")).min() else {
                if !rest.is_empty() {
                    parts.push(Part::Text(rest));
                }
                *pos = source.len();
                return match until.first() {
                    Some(what) => Err(TemplateError::Unclosed { line: line_at(source.len()), what }),
                    None => Ok((parts, None)),
                };
            };
            if open > 0 {
                parts.push(Part::Text(&rest[..open]));
            }
            let start = *pos + open;
            let (closer, what) = if rest[open..].starts_with("{{") { ("}}", "{{") } else { ("%}", "{%") };
            let close = source[start..].find(closer).ok_or(TemplateError::Unclosed { line: line_at(start), what })?;
            let inside = source[start + 2..start + close].trim();
            *pos = start + close + 2;
            if what == "{{" {
                let mut pieces = inside.split('|').map(str::trim);
                parts.push(Part::Print { path: pieces.next().unwrap_or(""), filters: pieces.collect() });
                continue;
            }
            let words: Vec<&str> = inside.split_whitespace().collect();
            match words.as_slice() {
                ["if", path] | ["if", "not", path] => {
                    let (then, ended) = Self::block(source, pos, &["endif", "else"])?;
                    let otherwise = if ended == Some("else") { Self::block(source, pos, &["endif"])?.0 } else { Vec::new() };
                    parts.push(Part::If { path, negate: words.len() == 3, then, otherwise });
                }
                ["for", item, "in", list] => {
                    let (body, _) = Self::block(source, pos, &["endfor"])?;
                    parts.push(Part::For { item, list, body });
                }
                [tag @ ("endif" | "else" | "endfor")] => {
                    return match until.iter().find(|u| *u == tag) {
                        Some(found) => Ok((parts, Some(found))),
                        None => Err(TemplateError::Unexpected { line: line_at(start), tag: ["endif", "else", "endfor"].into_iter().find(|t| t == tag).unwrap() }),
                    };
                }
                _ => return Err(TemplateError::UnknownTag { line: line_at(start), tag: inside.to_string() }),
            }
        }
    }

    fn render(&self, data: &Value) -> Result<String, TemplateError> {
        let mut out = String::new();
        let mut scope = Scope { root: data, locals: Vec::new(), counters: Vec::new() };
        Self::render_parts(&self.parts, &mut scope, &mut out)?;
        Ok(out)
    }

    fn render_parts<'v>(parts: &'v [Part<'t>], scope: &mut Scope<'v>, out: &mut String) -> Result<(), TemplateError>
    where
        't: 'v,
    {
        for part in parts {
            match part {
                Part::Text(text) => out.push_str(text),
                Part::Print { path: "loop.index", .. } => out.push_str(&scope.counters.last().map_or(0, |n| n + 1).to_string()),
                Part::Print { path, filters } => {
                    let mut text = match scope.lookup(path) {
                        Some(v) => v.to_string(),
                        None if filters.iter().any(|f| f.starts_with("default")) => String::new(),
                        None => return Err(TemplateError::Missing(path.to_string())),
                    };
                    for filter in filters {
                        text = apply(filter, text)?;
                    }
                    out.push_str(&text);
                }
                Part::If { path, negate, then, otherwise } => {
                    let truth = scope.lookup(path).is_some_and(Value::truthy) != *negate;
                    Self::render_parts(if truth { then } else { otherwise }, scope, out)?;
                }
                Part::For { item, list, body } => {
                    let Some(Value::List(items)) = scope.lookup(list) else {
                        return Err(TemplateError::NotAList(list.to_string()));
                    };
                    for (i, value) in items.iter().enumerate() {
                        scope.locals.push((item, value));
                        scope.counters.push(i);
                        let result = Self::render_parts(body, scope, out);
                        scope.counters.pop();
                        scope.locals.pop();
                        result?;
                    }
                }
            }
        }
        Ok(())
    }
}

const INVOICE: &str = "Invoice for {{ customer.name | title }} ({{ customer.id | pad:6 }})
{% if customer.vip %}Thank you for being a VIP customer!
{% else %}Standard terms apply.
{% endif %}{% for line in lines %}{{ loop.index }}. {{ line.item | upper }} x{{ line.qty }}{% if line.note %} -- {{ line.note | escape }}{% endif %}
{% for tag in line.tags %}   #{{ tag }}
{% endfor %}{% endfor %}{% if not lines %}(no lines)
{% endif %}Contact: {{ customer.email | default:none given }}; {{ lines | len }} chars of lines; first tag {{ lines.0.tags.0 | default:- }}
";

fn customer(name: &str, id: i64, vip: bool) -> Value {
    Value::from([("name", name.into()), ("id", id.into()), ("vip", vip.into())])
}

fn main() {
    let template = match Template::compile(INVOICE) {
        Ok(t) => t,
        Err(e) => return println!("compile error: {e}"),
    };
    let line = |item: &str, qty: i64, note: &str, tags: Vec<&str>| Value::from([("item", item.into()), ("qty", qty.into()), ("note", note.into()), ("tags", tags.into())]);
    let first = Value::from([
        ("customer", customer("ada lovelace", 42, true)),
        ("lines", vec![line("engine", 1, "fragile & <heavy>", vec!["bulk", "insured"]), line("cards", 500, "", vec![]), line("oil", 3, "keep upright", vec!["liquid"])].into()),
    ]);
    let second = Value::from([("customer", customer("bob", 123456, false)), ("lines", Value::List(vec![]))]);
    for data in [&first, &second] {
        match template.render(data) {
            Ok(text) => print!("{text}---\n"),
            Err(e) => println!("render error: {e}"),
        }
    }
    println!("{:?}", template.render(&Value::from([("lines", Value::from(3))])).unwrap_err().to_string());
    let sources = ["{{ a | shout }}", "{% if a %}x", "x {% endfor %}", "{{ a", "a\nb {% while x %}", "{% for x in a %}{{ x }}{% endfor %}", "{% if a %}{% else %}no{% endif %}{{ a.b.c }}", "plain {text} }} only"];
    let data = Value::from([("a", "text".into())]);
    for source in sources {
        let result = Template::compile(source).and_then(|t| t.render(&data));
        println!("{source:?} -> {}", result.map_or_else(|e| format!("error: {e}"), |s| format!("{s:?}")));
    }
}
