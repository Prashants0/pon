//! Converts between JSON, a TOML subset and CSV through one document model.


use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::{self, Write};
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Array(Vec<Json>),
    Object(Object),
}

/// Keeps the order in which keys were added.
#[derive(Debug, Clone, PartialEq, Default)]
struct Object {
    entries: Vec<(String, Json)>,
    index: BTreeMap<String, usize>,
}

impl Object {
    fn insert(&mut self, key: impl Into<String>, value: Json) -> Option<Json> {
        let key = key.into();
        match self.index.get(&key) {
            Some(&i) => Some(std::mem::replace(&mut self.entries[i].1, value)),
            None => {
                self.index.insert(key.clone(), self.entries.len());
                self.entries.push((key, value));
                None
            }
        }
    }

    fn get(&self, key: &str) -> Option<&Json> {
        self.index.get(key).map(|&i| &self.entries[i].1)
    }

    fn entry(&mut self, key: &str, default: impl FnOnce() -> Json) -> &mut Json {
        let i = match self.index.get(key) {
            Some(&i) => i,
            None => {
                self.insert(key, default());
                self.entries.len() - 1
            }
        };
        &mut self.entries[i].1
    }

    fn iter(&self) -> impl Iterator<Item = (&str, &Json)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v))
    }
}

impl<K: Into<String>> FromIterator<(K, Json)> for Object {
    fn from_iter<I: IntoIterator<Item = (K, Json)>>(iter: I) -> Self {
        let mut o = Object::default();
        for (k, v) in iter {
            o.insert(k, v);
        }
        o
    }
}



impl From<bool> for Json {
    fn from(v: bool) -> Json {
        Json::Bool(v)
    }
}

impl From<i64> for Json {
    fn from(v: i64) -> Json {
        Json::Int(v)
    }
}

impl From<i32> for Json {
    fn from(v: i32) -> Json {
        Json::Int(v.into())
    }
}

impl From<f64> for Json {
    fn from(v: f64) -> Json {
        Json::Float(v)
    }
}

impl From<&str> for Json {
    fn from(v: &str) -> Json {
        Json::Str(v.into())
    }
}

impl From<String> for Json {
    fn from(v: String) -> Json {
        Json::Str(v)
    }
}

impl From<Vec<Json>> for Json {
    fn from(v: Vec<Json>) -> Json {
        Json::Array(v)
    }
}

impl From<Object> for Json {
    fn from(v: Object) -> Json {
        Json::Object(v)
    }
}

impl Json {
    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(o) => o.get(key),
            Json::Array(a) => a.get(key.parse::<usize>().ok()?),
            _ => None,
        }
    }

    /// `a.0.b` style access.
    fn path(&self, path: &str) -> Option<&Json> {
        path.split('.').filter(|p| !p.is_empty()).try_fold(self, |v, key| v.get(key))
    }

    fn type_name(&self) -> &'static str {
        match self {
            Json::Null => "null",
            Json::Bool(_) => "boolean",
            Json::Int(_) => "integer",
            Json::Float(_) => "float",
            Json::Str(_) => "string",
            Json::Array(_) => "array",
            Json::Object(_) => "table",
        }
    }

    fn depth(&self) -> usize {
        match self {
            Json::Array(a) => 1 + a.iter().map(Json::depth).max().unwrap_or(0),
            Json::Object(o) => 1 + o.iter().map(|(_, v)| v.depth()).max().unwrap_or(0),
            _ => 0,
        }
    }

    fn pretty(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, Some(2), 0).expect("writing to a string cannot fail");
        out
    }

    fn write<W: Write>(&self, w: &mut W, indent: Option<usize>, level: usize) -> fmt::Result {
        let newline = |w: &mut W, level: usize| match indent {
            Some(n) => write!(w, "\n{:1$}", "", n * level),
            None => Ok(()),
        };
        match self {
            Json::Null => w.write_str("null"),
            Json::Bool(b) => write!(w, "{b}"),
            Json::Int(i) => write!(w, "{i}"),
            Json::Float(x) if x.fract() == 0.0 && x.abs() < 1e15 => write!(w, "{x:.1}"),
            Json::Float(x) => write!(w, "{x}"),
            Json::Str(s) => write_escaped(w, s),
            Json::Array(a) if a.is_empty() => w.write_str("[]"),
            Json::Array(a) => {
                w.write_char('[')?;
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        w.write_char(',')?;
                    }
                    newline(w, level + 1)?;
                    v.write(w, indent, level + 1)?;
                }
                newline(w, level)?;
                w.write_char(']')
            }
            Json::Object(o) if o.entries.is_empty() => w.write_str("{}"),
            Json::Object(o) => {
                w.write_char('{')?;
                for (i, (k, v)) in o.iter().enumerate() {
                    if i > 0 {
                        w.write_char(',')?;
                    }
                    newline(w, level + 1)?;
                    write_escaped(w, k)?;
                    w.write_str(if indent.is_some() { ": " } else { ":" })?;
                    v.write(w, indent, level + 1)?;
                }
                newline(w, level)?;
                w.write_char('}')
            }
        }
    }
}

fn write_escaped<W: Write + ?Sized>(w: &mut W, s: &str) -> fmt::Result {
    w.write_char('"')?;
    for c in s.chars() {
        match c {
            '"' => w.write_str("\\\"")?,
            '\\' => w.write_str("\\\\")?,
            '\n' => w.write_str("\\n")?,
            '\t' => w.write_str("\\t")?,
            '\r' => w.write_str("\\r")?,
            c if (c as u32) < 0x20 => write!(w, "\\u{:04x}", c as u32)?,
            c => w.write_char(c)?,
        }
    }
    w.write_char('"')
}

impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write(f, None, 0)
    }
}

// ------------------------------------------------------------------ errors --

#[derive(Debug, Clone, PartialEq, Eq)]
struct Position {
    line: usize,
    column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ConvertError {
    Syntax { format: &'static str, at: Position, message: String },
    Duplicate { key: String, line: usize },
    Shape(String),
    UnknownFormat(String),
}

impl fmt::Display for ConvertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConvertError::Syntax { format, at: Position { line, column }, message } => {
                write!(f, "{format} {line}:{column}: {message}")
            }
            ConvertError::Duplicate { key, line } => write!(f, "line {line}: '{key}' is defined twice"),
            ConvertError::Shape(m) => write!(f, "cannot convert: {m}"),
            ConvertError::UnknownFormat(s) => write!(f, "unknown format '{s}'"),
        }
    }
}

impl Error for ConvertError {}

type Result<T> = std::result::Result<T, ConvertError>;

// ----------------------------------------------------------------- scanner --

struct Scanner<'a> {
    format: &'static str,
    text: &'a str,
    pos: usize,
}

impl<'a> Scanner<'a> {
    fn new(format: &'static str, text: &'a str) -> Self {
        Self { format, text, pos: 0 }
    }

    fn rest(&self) -> &'a str {
        &self.text[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, s: &str) -> bool {
        let hit = self.rest().starts_with(s);
        if hit {
            self.pos += s.len();
        }
        hit
    }

    fn skip(&mut self, set: &[char]) {
        let rest = self.rest();
        self.pos += rest.len() - rest.trim_start_matches(set).len();
    }

    fn take(&mut self, pred: fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        let n = rest.find(|c| !pred(c)).unwrap_or(rest.len());
        self.pos += n;
        &rest[..n]
    }

    fn position(&self) -> Position {
        let before = &self.text[..self.pos];
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
        Position { line, column }
    }

    fn error<T>(&self, message: impl Into<String>) -> Result<T> {
        Err(ConvertError::Syntax { format: self.format, at: self.position(), message: message.into() })
    }

    fn quoted(&mut self) -> Result<String> {
        self.pos += 1;
        let mut out = String::new();
        loop {
            let Some(c) = self.bump() else { return self.error("unterminated string") };
            match c {
                '"' => return Ok(out),
                '\n' => return self.error("line break in string"),
                '\\' => match self.bump() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('b') => out.push('\u{8}'),
                    Some('f') => out.push('\u{c}'),
                    Some(c @ ('"' | '\\' | '/')) => out.push(c),
                    Some('u') => {
                        let mut code = self.hex4()?;
                        if (0xD800..0xDC00).contains(&code) && self.eat("\\u") {
                            let low = self.hex4()?;
                            code = 0x10000 + ((code - 0xD800) << 10) + (low.wrapping_sub(0xDC00) & 0x3FF);
                        }
                        out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                    }
                    _ => return self.error("unknown escape"),
                },
                c => out.push(c),
            }
        }
    }

    fn hex4(&mut self) -> Result<u32> {
        let Some(digits) = self.rest().get(..4) else { return self.error("expected four hex digits") };
        match u32::from_str_radix(digits, 16) {
            Ok(n) => {
                self.pos += 4;
                Ok(n)
            }
            Err(e) => self.error(format!("bad escape: {e}")),
        }
    }

    fn number(&mut self) -> Result<Json> {
        let start = self.pos;
        let text = self.take(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E' | '_'));
        let clean: String = if text.contains('_') { text.replace('_', "") } else { text.into() };
        if let Ok(i) = clean.parse::<i64>() {
            return Ok(Json::Int(i));
        }
        match clean.parse::<f64>() {
            Ok(x) if x.is_finite() => Ok(Json::Float(x)),
            _ => {
                self.pos = start;
                self.error(format!("bad number '{text}'"))
            }
        }
    }
}

// -------------------------------------------------------------------- JSON --

const BLANK: &[char] = &[' ', '\n', '\t', '\r'];

fn json_value(s: &mut Scanner, depth: usize) -> Result<Json> {
    if depth > 64 {
        return s.error("nested too deeply");
    }
    s.skip(BLANK);
    let value = match s.peek() {
        None => return s.error("unexpected end"),
        Some('{') => {
            s.bump();
            let mut o = Object::default();
            s.skip(BLANK);
            if !s.eat("}") {
                loop {
                    s.skip(BLANK);
                    if s.peek() != Some('"') {
                        return s.error("expected a key");
                    }
                    let line = s.position().line;
                    let key = s.quoted()?;
                    s.skip(BLANK);
                    if !s.eat(":") {
                        return s.error("expected ':'");
                    }
                    let value = json_value(s, depth + 1)?;
                    if o.insert(key.as_str(), value).is_some() {
                        return Err(ConvertError::Duplicate { key, line });
                    }
                    s.skip(BLANK);
                    if s.eat("}") {
                        break;
                    }
                    if !s.eat(",") {
                        return s.error("expected ',' or '}'");
                    }
                }
            }
            Json::Object(o)
        }
        Some('[') => {
            s.bump();
            let mut a = Vec::new();
            s.skip(BLANK);
            while !s.eat("]") {
                if !a.is_empty() && !s.eat(",") {
                    return s.error("expected ',' or ']'");
                }
                a.push(json_value(s, depth + 1)?);
                s.skip(BLANK);
            }
            Json::Array(a)
        }
        Some('"') => Json::Str(s.quoted()?),
        Some('-' | '0'..='9') => s.number()?,
        Some(_) if s.eat("true") => Json::Bool(true),
        Some(_) if s.eat("false") => Json::Bool(false),
        Some(_) if s.eat("null") => Json::Null,
        Some(c) => return s.error(format!("unexpected '{c}'")),
    };
    Ok(value)
}

impl FromStr for Json {
    type Err = ConvertError;

    fn from_str(text: &str) -> Result<Json> {
        let mut s = Scanner::new("json", text);
        let v = json_value(&mut s, 0)?;
        s.skip(BLANK);
        if s.peek().is_some() {
            return s.error("text after the document");
        }
        Ok(v)
    }
}

// -------------------------------------------------------------------- TOML --

fn toml_key(s: &mut Scanner) -> Result<Vec<String>> {
    let mut path = Vec::new();
    loop {
        s.skip(&[' ', '\t']);
        let part = if s.peek() == Some('"') {
            s.quoted()?
        } else {
            s.take(|c| c.is_alphanumeric() || c == '-' || c == '_').to_string()
        };
        if part.is_empty() {
            return s.error("expected a key");
        }
        path.push(part);
        s.skip(&[' ', '\t']);
        if !s.eat(".") {
            return Ok(path);
        }
    }
}

fn toml_value(s: &mut Scanner) -> Result<Json> {
    s.skip(&[' ', '\t']);
    match s.peek() {
        Some('"') => s.quoted().map(Json::Str),
        Some('\'') => {
            s.bump();
            let text = s.take(|c| c != '\'' && c != '\n').to_string();
            if s.eat("'") { Ok(Json::Str(text)) } else { s.error("unterminated literal") }
        }
        Some('[') => {
            s.bump();
            let mut items = vec![];
            loop {
                skip_lines(s);
                if s.eat("]") {
                    return Ok(items.into());
                }
                items.push(toml_value(s)?);
                skip_lines(s);
                if !s.eat(",") && s.peek() != Some(']') {
                    return s.error("expected ',' or ']'");
                }
            }
        }
        Some('{') => {
            s.bump();
            let mut table = Object::default();
            loop {
                s.skip(&[' ', '\t']);
                if s.eat("}") {
                    return Ok(table.into());
                }
                assign(s, &mut table)?;
                s.skip(&[' ', '\t']);
                if !s.eat(",") && s.peek() != Some('}') {
                    return s.error("expected ',' or '}'");
                }
            }
        }
        _ if s.eat("true") => Ok(true.into()),
        _ if s.eat("false") => Ok(false.into()),
        Some('+' | '-' | '0'..='9') => s.number(),
        Some(c) => s.error(format!("unexpected {c:?}")),
        None => s.error("unexpected end"),
    }
}

fn skip_lines(s: &mut Scanner) {
    loop {
        s.skip(BLANK);
        if !s.eat("#") {
            return;
        }
        s.take(|c| c != '\n');
    }
}

fn assign(s: &mut Scanner, table: &mut Object) -> Result<()> {
    let line = s.position().line;
    let path = toml_key(s)?;
    if !s.eat("=") {
        return s.error("expected '='");
    }
    let value = toml_value(s)?;
    let Some((last, parents)) = path.split_last() else { return s.error("expected a key") };
    let target = descend(table, parents, line)?;
    match target.insert(last.as_str(), value) {
        None => Ok(()),
        Some(_) => Err(ConvertError::Duplicate { key: path.join("."), line }),
    }
}

/// Finds or creates the table at `path`; in arrays of tables the last one counts.
fn descend<'t>(root: &'t mut Object, path: &[String], line: usize) -> Result<&'t mut Object> {
    let mut at = root;
    for key in path {
        let mut next = at.entry(key, || Json::Object(Object::default()));
        if let Json::Array(items) = next {
            next = match items.last_mut() {
                Some(v) => v,
                None => return Err(ConvertError::Duplicate { key: key.clone(), line }),
            };
        }
        at = match next {
            Json::Object(o) => o,
            _ => return Err(ConvertError::Duplicate { key: key.clone(), line }),
        };
    }
    Ok(at)
}

fn from_toml(text: &str) -> Result<Json> {
    let mut s = Scanner::new("toml", text);
    let mut root = Object::default();
    let mut current: Vec<String> = Vec::new();
    loop {
        skip_lines(&mut s);
        let line = s.position().line;
        if s.peek().is_none() {
            return Ok(Json::Object(root));
        }
        if s.eat("[[") {
            current = toml_key(&mut s)?;
            if !s.eat("]]") {
                return s.error("expected ']]'");
            }
            let (last, parents) = current.split_last().expect("keys are not empty");
            let parent = descend(&mut root, parents, line)?;
            match parent.entry(last, || Json::Array(Vec::new())) {
                Json::Array(a) => a.push(Object::default().into()),
                other => return s.error(format!("'{last}' is a {}", other.type_name())),
            }
        } else if s.eat("[") {
            current = toml_key(&mut s)?;
            if !s.eat("]") {
                return s.error("expected ']'");
            }
            descend(&mut root, &current, line)?;
        } else {
            let table = descend(&mut root, &current, line)?;
            assign(&mut s, table)?;
            s.skip(&[' ', '\t', '\r']);
            if !matches!(s.peek(), None | Some('\n') | Some('#')) {
                return s.error("expected end of line");
            }
        }
    }
}

fn toml_name(key: &str) -> String {
    let plain = !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if plain { key.to_string() } else { Json::from(key).to_string() }
}

fn to_toml(doc: &Json) -> Result<String> {
    fn inline(v: &Json, out: &mut String) -> Result<()> {
        match v {
            Json::Null => return Err(ConvertError::Shape("toml has no null".to_string())),
            Json::Array(a) => {
                out.push('[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    inline(v, out)?;
                }
                out.push(']');
            }
            Json::Object(o) => {
                out.push_str("{ ");
                for (i, (k, v)) in o.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    *out += &toml_name(k);
                    *out += " = ";
                    inline(v, out)?;
                }
                out.push_str(" }");
            }
            other => out.push_str(&other.to_string()),
        }
        Ok(())
    }

    fn table(o: &Object, path: &mut Vec<String>, out: &mut String) -> Result<()> {
        let is_table = |v: &Json| match v {
            Json::Object(_) => true,
            Json::Array(a) => !a.is_empty() && a.iter().all(|v| matches!(v, Json::Object(_))),
            _ => false,
        };
        for (k, v) in o.iter().filter(|(_, v)| !is_table(v)) {
            write!(out, "{} = ", toml_name(k)).unwrap();
            inline(v, out)?;
            out.push('\n');
        }
        for (k, v) in o.iter().filter(|(_, v)| is_table(v)) {
            path.push(toml_name(k));
            match v {
                Json::Object(inner) => {
                    writeln!(out, "\n[{}]", path.join(".")).unwrap();
                    table(inner, path, out)?;
                }
                Json::Array(items) => {
                    for item in items {
                        writeln!(out, "\n[[{}]]", path.join(".")).unwrap();
                        if let Json::Object(inner) = item {
                            table(inner, path, out)?;
                        }
                    }
                }
                _ => unreachable!(),
            }
            path.pop();
        }
        Ok(())
    }

    match doc {
        Json::Object(o) => {
            let mut out = String::new();
            table(o, &mut Vec::new(), &mut out)?;
            Ok(out)
        }
        other => Err(ConvertError::Shape(format!("a toml document is a table, not a {}", other.type_name()))),
    }
}

// --------------------------------------------------------------------- CSV --

fn csv_records(text: &str) -> Result<Vec<Vec<(String, bool)>>> {
    let mut s = Scanner::new("csv", text);
    let mut records = Vec::new();
    let mut record = Vec::new();
    while s.peek().is_some() {
        if s.eat("\"") {
            let mut field = String::new();
            loop {
                field += s.take(|c| c != '"');
                if s.eat("\"\"") {
                    field.push('"');
                } else if s.eat("\"") {
                    break;
                } else {
                    return s.error("unterminated quote");
                }
            }
            record.push((field, true));
        } else {
            record.push((s.take(|c| !matches!(c, ',' | '\n' | '\r')).to_string(), false));
        }
        if s.eat(",") {
            if matches!(s.peek(), None | Some('\n')) {
                record.push((String::new(), false));
            } else {
                continue;
            }
        }
        s.eat("\r");
        if !s.eat("\n") && s.peek().is_some() {
            return s.error("expected ',' or end of line");
        }
        records.push(std::mem::take(&mut record));
    }
    Ok(records)
}

fn guess(field: String, quoted: bool) -> Json {
    if quoted {
        return Json::Str(field);
    }
    match field.as_str() {
        "" => Json::Null,
        "true" => Json::Bool(true),
        "false" => Json::Bool(false),
        s => s
            .parse()
            .map(Json::Int)
            .or_else(|_| s.parse().map(Json::Float))
            .unwrap_or_else(|_: std::num::ParseFloatError| Json::Str(field)),
    }
}

fn from_csv(text: &str) -> Result<Json> {
    let mut records = csv_records(text)?.into_iter();
    let Some(header) = records.next() else { return Ok(Json::Array(vec![])) };
    let mut rows = Vec::new();
    for (n, r) in records.enumerate() {
        if r.len() != header.len() {
            return Err(ConvertError::Shape(format!("record {} has {} fields, expected {}", n + 2, r.len(), header.len())));
        }
        let row: Object = header.iter().zip(r).map(|((k, _), (v, q))| (k.as_str(), guess(v, q))).collect();
        rows.push(Json::Object(row));
    }
    Ok(Json::Array(rows))
}

fn to_csv(doc: &Json) -> Result<String> {
    let rows = match doc {
        Json::Array(a) => a,
        Json::Object(o) => match o.entries.as_slice() {
            [(_, Json::Array(a))] => a,
            _ => return Err(ConvertError::Shape("csv needs a list of tables".into())),
        },
        v => return Err(ConvertError::Shape(format!("csv needs a list, not a {}", v.type_name()))),
    };
    let mut columns: Vec<&str> = Vec::new();
    for row in rows {
        let Json::Object(o) = row else {
            return Err(ConvertError::Shape(format!("a csv row must be a table, not a {}", row.type_name())));
        };
        for (k, _) in o.iter() {
            if !columns.contains(&k) {
                columns.push(k);
            }
        }
    }
    let quote = |s: &str| -> String {
        if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
    };
    let mut out = columns.iter().map(|c| quote(c)).collect::<Vec<_>>().join(",") + "\n";
    for row in rows {
        let cells: Vec<String> = columns
            .iter()
            .map(|c| match row.get(c) {
                None | Some(Json::Null) => String::new(),
                Some(Json::Str(s)) => quote(s),
                Some(v) => quote(&v.to_string()),
            })
            .collect();
        out += &cells.join(",");
        out.push('\n');
    }
    Ok(out)
}

// --------------------------------------------------------------- converter --

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Format {
    Json,
    Toml,
    Csv,
}

impl TryFrom<&str> for Format {
    type Error = ConvertError;

    fn try_from(s: &str) -> Result<Self> {
        match s.rsplit('.').next() {
            Some("json") => Ok(Format::Json),
            Some("toml") => Ok(Format::Toml),
            Some("csv") => Ok(Format::Csv),
            _ => Err(ConvertError::UnknownFormat(s.to_string())),
        }
    }
}

impl Format {
    fn read(self, text: &str) -> Result<Json> {
        match self {
            Format::Json => text.parse(),
            Format::Toml => from_toml(text),
            Format::Csv => from_csv(text),
        }
    }

    fn write(self, doc: &Json) -> Result<String> {
        match self {
            Format::Json => Ok(doc.pretty() + "\n"),
            Format::Toml => to_toml(doc),
            Format::Csv => to_csv(doc),
        }
    }
}

fn convert(text: &str, from: &str, to: &str) -> std::result::Result<String, Box<dyn Error>> {
    let (from, to) = (Format::try_from(from)?, Format::try_from(to)?);
    if from == to {
        return Err("nothing to convert".into());
    }
    Ok(to.write(&from.read(text)?)?)
}

const CONFIG: &str = r#"# build settings
title = "Pond \"X\""
ratio = 2.50
big = 1_000_000
tags = ["a", 'b\n', # comment
        "ü"]

[server]
host = "localhost"
ports = [8000, 8001]
limits.cpu = 0.5
"odd key" = true

[server.tls]
enabled = false

[[jobs]]
name = "build"
env = { CI = "1", LEVEL = 3 }

[[jobs]]
name = "test"
"#;

const TABLE: &str = "id,name,score,note\n1,Ada,9.5,\"likes \"\"math\"\", tea\"\n2,Bo,7,\n3,\"42\",,\"two\nlines\"\n";

fn heavy(n: usize) -> Result<(usize, usize, bool)> {
    let rows: Vec<Json> = (0..n as i64)
        .map(|i| {
            Object::from_iter([
                ("id", Json::from(i)),
                ("name", format!("name \"{}\"", i * 31 % 17).into()),
                ("ratio", (i as f64 / 8.0).into()),
                ("tags", vec![Json::from(i % 2 == 0), Json::Null, "x\ty".into()].into()),
            ])
            .into()
        })
        .collect();
    let doc = Json::Object([("rows", Json::Array(rows))].into_iter().collect());
    let text = doc.to_string();
    let again: Json = text.parse()?;
    let csv = to_csv(&again)?;
    let back = from_csv(&csv)?;
    Ok((text.len(), csv.len(), again == doc && back.get("0").is_some()))
}

fn main() {
    let scale = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(30);
    for (text, from, to) in [
        (CONFIG, "config.toml", "json"),
        (TABLE, "table.csv", "json"),
        (TABLE, "csv", "toml"),
        (r#"{"a": [1, 2.0, -3e2], "b": {"c": "\u00e9\ud83d\ude00\n", "d": {}}, "e": [{"x": 1}, {"y": [[]]}]}"#, "json", "toml"),
        (r#"[{"a": 1, "b": "x,y"}, {"b": true, "c": [1, 2]}]"#, "json", "csv"),
        ("{\"a\": 1, \"a\": 2}", "json", "csv"),
        ("[1, 2\n 3]", "json", "csv"),
        ("[1, 2]", "json", "csv"),
        ("{\"a\": tru}", "json", "toml"),
        ("\"ab\\x\"", "json", "toml"),
        ("[1]", "json", "toml"),
        ("{\"a\": null}", "json", "toml"),
        ("a = 1\na.b = 2", "toml", "json"),
        ("a = 1 b", "toml", "json"),
        ("[t]\nx = 12-3", "toml", "json"),
        ("a,b\n1", "csv", "json"),
        ("", "yaml", "json"),
        ("", "json", "a.json"),
    ] {
        match convert(text, from, to) {
            Ok(out) => println!("--- {from} -> {to}\n{out}"),
            Err(e) => println!("--- {from} -> {to}: error: {e}"),
        }
    }
    let doc = from_toml(CONFIG).unwrap();
    for path in ["server.ports.1", "jobs.0.env.LEVEL", "jobs.7", "title", ""] {
        match doc.path(path) {
            Some(v) => println!("{path:?} = {} ({}, depth {})", v.to_string().chars().take(30).collect::<String>(), v.type_name(), v.depth()),
            None => println!("{path:?} is missing"),
        }
    }
    println!("{:?}", heavy(scale));
}

#[test]
fn json_round_trip() -> std::result::Result<(), ConvertError> {
    let text = r#"{"b":[1,2.5,null,true],"a":{"x":"\"\\\n"}}"#;
    let doc: Json = text.parse()?;
    assert_eq!(doc.to_string(), text);
    assert_eq!(doc.pretty().parse::<Json>()?, doc);
    Ok(())
}

#[test]
fn toml_round_trip() {
    let doc = from_toml(CONFIG).unwrap();
    let text = to_toml(&doc).unwrap();
    assert_eq!(from_toml(&text).unwrap().path("jobs.0.env.CI"), Some(&Json::from("1")));
    assert_eq!(doc.path("server.limits.cpu"), Some(&Json::Float(0.5)));
}

#[test]
fn positions() {
    let e = "{\n  \"a\": ?}".parse::<Json>().unwrap_err();
    let ConvertError::Syntax { at, .. } = e else { panic!("wrong error {e:?}") };
    assert_eq!(at, Position { line: 2, column: 8 });
}

#[test]
fn csv_quotes() {
    let doc = from_csv(TABLE).unwrap();
    assert_eq!(doc.path("0.note"), Some(&"likes \"math\", tea".into()));
    assert_eq!(doc.path("2.name"), Some(&"42".into()));
    assert_eq!(to_csv(&doc).unwrap(), TABLE.replace("\"42\"", "42"));
}

#[test]
fn deep_nesting_is_an_error() {
    let text = "[".repeat(100);
    assert!(text.parse::<Json>().unwrap_err().to_string().contains("nested too deeply"));
}

#[test]
fn objects_keep_order() {
    let mut o: Object = [("z", Json::Null), ("a", 1.into())].into_iter().collect();
    assert_eq!(o.insert("z", 2.into()), Some(Json::Null));
    assert_eq!(o.iter().map(|(k, _)| k).collect::<String>(), "za");
}
