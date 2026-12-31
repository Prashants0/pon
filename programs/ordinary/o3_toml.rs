//! A parser for a useful part of TOML: tables, dotted keys, strings, numbers,
//! booleans, arrays and inline tables; then typed lookups by path.
use std::collections::BTreeMap;
use std::fmt;
use std::num::{ParseFloatError, ParseIntError};
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Array(Vec<Value>),
    Table(BTreeMap<String, Value>),
}

#[derive(Debug)]
pub enum TomlError {
    Syntax { line: usize, message: String },
    Int(usize, ParseIntError),
    Float(usize, ParseFloatError),
    Duplicate { line: usize, key: String },
    Missing(String),
    WrongType { path: String, expected: &'static str, found: &'static str },
}

impl fmt::Display for TomlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use TomlError::*;
        match self {
            Syntax { line, message } => write!(f, "line {line}: {message}"),
            Int(line, e) => write!(f, "line {line}: bad integer: {e}"),
            Float(line, e) => write!(f, "line {line}: bad float: {e}"),
            Duplicate { line, key } => write!(f, "line {line}: key `{key}` is defined twice"),
            Missing(path) => write!(f, "no value at `{path}`"),
            WrongType { path, expected, found } => write!(f, "`{path}` should be {expected} but is {found}"),
        }
    }
}

impl std::error::Error for TomlError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            TomlError::Int(_, e) => Some(e),
            TomlError::Float(_, e) => Some(e),
            _ => None,
        }
    }
}

impl Value {
    fn type_name(&self) -> &'static str {
        match self {
            Value::Str(_) => "a string",
            Value::Int(_) => "an integer",
            Value::Float(_) => "a float",
            Value::Bool(_) => "a boolean",
            Value::Array(_) => "an array",
            Value::Table(_) => "a table",
        }
    }

    pub fn get(&self, path: &str) -> Option<&Value> {
        path.split('.').try_fold(self, |value, part| match value {
            Value::Table(map) => map.get(part),
            Value::Array(items) => part.parse::<usize>().ok().and_then(|i| items.get(i)),
            _ => None,
        })
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Str(s) => write!(f, "{s:?}"),
            Value::Int(i) => write!(f, "{i}"),
            Value::Float(x) => write!(f, "{x:?}"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Array(items) => {
                f.write_str("[")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{item}")?;
                }
                f.write_str("]")
            }
            Value::Table(map) => {
                f.write_str("{ ")?;
                for (i, (k, v)) in map.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{k} = {v}")?;
                }
                f.write_str(" }")
            }
        }
    }
}

/// Conversion out of a `Value`, used by `Document::get`.
pub trait FromValue: Sized {
    const EXPECTED: &'static str;
    fn from_value(value: &Value) -> Option<Self>;
}

impl FromValue for i64 {
    const EXPECTED: &'static str = "an integer";
    fn from_value(value: &Value) -> Option<Self> {
        if let Value::Int(i) = value { Some(*i) } else { None }
    }
}
impl FromValue for f64 {
    const EXPECTED: &'static str = "a number";
    fn from_value(value: &Value) -> Option<Self> {
        match *value {
            Value::Float(x) => Some(x),
            Value::Int(i) => Some(i as f64),
            _ => None,
        }
    }
}
impl FromValue for bool {
    const EXPECTED: &'static str = "a boolean";
    fn from_value(value: &Value) -> Option<Self> {
        if let Value::Bool(b) = value { Some(*b) } else { None }
    }
}
impl FromValue for String {
    const EXPECTED: &'static str = "a string";
    fn from_value(value: &Value) -> Option<Self> {
        if let Value::Str(s) = value { Some(s.clone()) } else { None }
    }
}
impl<T: FromValue> FromValue for Vec<T> {
    const EXPECTED: &'static str = "an array";
    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Array(items) => items.iter().map(T::from_value).collect(),
            _ => None,
        }
    }
}

struct Scanner<'a> {
    rest: &'a str,
    line: usize,
}

impl<'a> Scanner<'a> {
    fn fail<T>(&self, message: impl Into<String>) -> Result<T, TomlError> {
        Err(TomlError::Syntax { line: self.line, message: message.into() })
    }

    fn skip_space(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', '\t']);
    }

    fn eat(&mut self, token: &str) -> bool {
        self.skip_space();
        match self.rest.strip_prefix(token) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn key(&mut self) -> Result<Vec<String>, TomlError> {
        let mut parts = Vec::new();
        loop {
            self.skip_space();
            let end = self
                .rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                .unwrap_or(self.rest.len());
            if end == 0 {
                return self.fail("expected a key");
            }
            parts.push(self.rest[..end].to_string());
            self.rest = &self.rest[end..];
            if !self.eat(".") {
                return Ok(parts);
            }
        }
    }

    fn string(&mut self) -> Result<String, TomlError> {
        let mut out = String::new();
        let mut chars = self.rest.char_indices();
        while let Some((i, c)) = chars.next() {
            match c {
                '"' => {
                    self.rest = &self.rest[i + 1..];
                    return Ok(out);
                }
                '\\' => match chars.next() {
                    Some((_, 'n')) => out.push('\n'),
                    Some((_, 't')) => out.push('\t'),
                    Some((_, '"')) => out.push('"'),
                    Some((_, '\\')) => out.push('\\'),
                    Some((_, other)) => return self.fail(format!("unknown escape `\\{other}`")),
                    None => break,
                },
                c => out.push(c),
            }
        }
        self.fail("string is never closed")
    }

    fn value(&mut self) -> Result<Value, TomlError> {
        self.skip_space();
        if self.eat("\"") {
            return self.string().map(Value::Str);
        }
        if self.eat("[") {
            let mut items = Vec::new();
            loop {
                if self.eat("]") {
                    break;
                }
                items.push(self.value()?);
                if !self.eat(",") && !self.rest.trim_start().starts_with(']') {
                    return self.fail("expected `,` or `]` in array");
                }
            }
            return Ok(Value::Array(items));
        }
        if self.eat("{") {
            let mut table = BTreeMap::new();
            while !self.eat("}") {
                let key = self.key()?;
                if !self.eat("=") {
                    return self.fail("expected `=` in inline table");
                }
                let value = self.value()?;
                insert(&mut table, &key, value, self.line)?;
                if !self.eat(",") && !self.rest.trim_start().starts_with('}') {
                    return self.fail("expected `,` or `}` in inline table");
                }
            }
            return Ok(Value::Table(table));
        }
        let end = self.rest.find([',', ']', '}', '#', ' ', '\t']).unwrap_or(self.rest.len());
        let word = &self.rest[..end];
        self.rest = &self.rest[end..];
        match word {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            "" => self.fail("expected a value"),
            _ if word.contains(['.', 'e', 'E']) && !word.starts_with("0x") => {
                f64::from_str(&word.replace('_', "")).map(Value::Float).map_err(|e| TomlError::Float(self.line, e))
            }
            _ => {
                let clean = word.replace('_', "");
                let parsed = match clean.strip_prefix("0x") {
                    Some(hex) => i64::from_str_radix(hex, 16),
                    None => clean.parse(),
                };
                parsed.map(Value::Int).map_err(|e| TomlError::Int(self.line, e))
            }
        }
    }
}

fn insert(table: &mut BTreeMap<String, Value>, key: &[String], value: Value, line: usize) -> Result<(), TomlError> {
    let (last, parents) = key.split_last().expect("keys are never empty");
    let target = descend(table, parents, line)?;
    if target.contains_key(last) {
        return Err(TomlError::Duplicate { line, key: key.join(".") });
    }
    target.insert(last.clone(), value);
    Ok(())
}

fn descend<'t>(mut table: &'t mut BTreeMap<String, Value>, path: &[String], line: usize) -> Result<&'t mut BTreeMap<String, Value>, TomlError> {
    for part in path {
        let entry = table.entry(part.clone()).or_insert_with(|| Value::Table(BTreeMap::new()));
        table = match entry {
            Value::Table(inner) => inner,
            other => {
                return Err(TomlError::Syntax { line, message: format!("`{part}` is {}, not a table", other.type_name()) });
            }
        };
    }
    Ok(table)
}

pub struct Document {
    root: Value,
}

impl FromStr for Document {
    type Err = TomlError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut root = BTreeMap::new();
        let mut current: Vec<String> = Vec::new();
        for (index, raw) in text.lines().enumerate() {
            let mut scanner = Scanner { rest: raw, line: index + 1 };
            scanner.skip_space();
            if scanner.rest.is_empty() || scanner.rest.starts_with('#') {
                continue;
            }
            if scanner.eat("[") {
                current = scanner.key()?;
                if !scanner.eat("]") {
                    return scanner.fail("expected `]` after the table name");
                }
                descend(&mut root, &current, scanner.line)?;
            } else {
                let key = scanner.key()?;
                if !scanner.eat("=") {
                    return scanner.fail(format!("expected `=` after `{}`", key.join(".")));
                }
                let value = scanner.value()?;
                let table = descend(&mut root, &current, scanner.line)?;
                insert(table, &key, value, scanner.line)?;
            }
            scanner.skip_space();
            if !scanner.rest.is_empty() && !scanner.rest.starts_with('#') {
                return scanner.fail(format!("unexpected `{}`", scanner.rest));
            }
        }
        Ok(Document { root: Value::Table(root) })
    }
}

impl Document {
    pub fn get<T: FromValue>(&self, path: &str) -> Result<T, TomlError> {
        let value = self.root.get(path).ok_or_else(|| TomlError::Missing(path.to_string()))?;
        T::from_value(value).ok_or(TomlError::WrongType {
            path: path.to_string(),
            expected: T::EXPECTED,
            found: value.type_name(),
        })
    }

    pub fn get_or<T: FromValue>(&self, path: &str, default: T) -> T {
        self.get(path).unwrap_or(default)
    }
}

const CONFIG: &str = r#"
# service settings
name = "gateway"
version = 3
debug = false
ratio = 0.75
big = 1_000_000
mask = 0xff

[server]
host = "0.0.0.0"   # all interfaces
port = 8080
tags = ["edge", "eu-west", "blue"]
limits = { rps = 250, burst = 1.5e3 }

[server.tls]
enabled = true
cert.path = "/etc/certs/a.pem"

[[ignored]]
"#;

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let good = CONFIG.rsplit_once("[[").map(|(head, _)| head).unwrap_or(CONFIG);
    let doc: Document = good.parse()?;
    println!("{}", doc.root);
    let name: String = doc.get("name")?;
    let port = doc.get::<i64>("server.port")?;
    let tags: Vec<String> = doc.get("server.tags")?;
    println!("{name} listens on {}:{port} with tags {}", doc.get::<String>("server.host")?, tags.join("/"));
    println!("ratio {} big {} mask {}", doc.get::<f64>("ratio")?, doc.get::<i64>("big")?, doc.get::<i64>("mask")?);
    println!("burst {:.1}, rps as float {}", doc.get::<f64>("server.limits.burst")?, doc.get::<f64>("server.limits.rps")?);
    println!("second tag: {:?}", doc.root.get("server.tags.1"));
    println!("tls: {} {}", doc.get::<bool>("server.tls.enabled")?, doc.get::<String>("server.tls.cert.path")?);
    println!("timeout default: {}", doc.get_or("server.timeout", 30i64));
    for path in ["server.port.x", "nope", "debug"] {
        match doc.get::<String>(path) {
            Ok(s) => println!("{path} = {s}"),
            Err(e) => println!("{path}: {e}"),
        }
    }
    let broken = [
        CONFIG,
        "a = 1\na = 2",
        "x = \"open",
        "n = 12x4",
        "f = 1.2.3",
        "a = 1\n[a]\nb = 2",
        "list = [1, 2",
        "k = \"v\" trailing",
        "= 3",
    ];
    for text in broken {
        match text.parse::<Document>() {
            Ok(doc) => println!("ok: {}", doc.root),
            Err(e) => {
                let source = std::error::Error::source(&e).map(|s| s.to_string());
                println!("error: {e}{}", source.map(|s| format!(" [{s}]")).unwrap_or_default());
            }
        }
    }
    let port: i64 = "port = 99999999999999999999".parse::<Document>()?.get("port")?;
    println!("unreachable {port}");
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        println!("fatal: {e}");
        std::process::exit(3);
    }
}
