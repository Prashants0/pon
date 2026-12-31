//! A small JSON reader and writer.
use std::collections::BTreeMap;
use std::fmt;
use std::iter::Peekable;
use std::ops::Index;
use std::str::{Chars, FromStr};

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

#[derive(Debug, Clone, PartialEq)]
enum ParseError {
    UnexpectedEnd,
    UnexpectedChar { found: char, at: usize },
    BadNumber(String),
    BadEscape(char),
    Trailing(usize),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::UnexpectedEnd => write!(f, "unexpected end of input"),
            ParseError::UnexpectedChar { found, at } => write!(f, "unexpected {found:?} at {at}"),
            ParseError::BadNumber(s) => write!(f, "bad number `{s}`"),
            ParseError::BadEscape(c) => write!(f, "bad escape \\{c}"),
            ParseError::Trailing(at) => write!(f, "trailing characters at {at}"),
        }
    }
}
impl std::error::Error for ParseError {}

type Result<T> = std::result::Result<T, ParseError>;

struct Parser<'a> {
    chars: Peekable<Chars<'a>>,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        Self { chars: text.chars().peekable(), pos: 0 }
    }

    fn bump(&mut self) -> Result<char> {
        self.pos += 1;
        self.chars.next().ok_or(ParseError::UnexpectedEnd)
    }

    fn skip_space(&mut self) {
        while self.chars.next_if(|c| c.is_ascii_whitespace()).is_some() {
            self.pos += 1;
        }
    }

    fn expect(&mut self, want: char) -> Result<()> {
        let at = self.pos;
        match self.bump()? {
            c if c == want => Ok(()),
            found => Err(ParseError::UnexpectedChar { found, at }),
        }
    }

    fn literal(&mut self, word: &str, value: Json) -> Result<Json> {
        word.chars().try_for_each(|c| self.expect(c))?;
        Ok(value)
    }

    fn value(&mut self) -> Result<Json> {
        self.skip_space();
        let at = self.pos;
        match self.chars.peek().copied() {
            None => Err(ParseError::UnexpectedEnd),
            Some('n') => self.literal("null", Json::Null),
            Some('t') => self.literal("true", Json::Bool(true)),
            Some('f') => self.literal("false", Json::Bool(false)),
            Some('"') => self.string().map(Json::String),
            Some('[') => self.array(),
            Some('{') => self.object(),
            Some('-' | '0'..='9') => self.number(),
            Some(found) => Err(ParseError::UnexpectedChar { found, at }),
        }
    }

    fn number(&mut self) -> Result<Json> {
        let mut text = String::new();
        while let Some(c) = self.chars.next_if(|c| matches!(c, '0'..='9' | '-' | '+' | '.' | 'e' | 'E')) {
            text.push(c);
            self.pos += 1;
        }
        text.parse().map(Json::Number).map_err(|_| ParseError::BadNumber(text))
    }

    fn string(&mut self) -> Result<String> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            match self.bump()? {
                '"' => return Ok(out),
                '\\' => match self.bump()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'u' => {
                        let code = (0..4).try_fold(0, |acc, _| {
                            let c = self.bump()?;
                            c.to_digit(16).map(|d| acc * 16 + d).ok_or(ParseError::BadEscape(c))
                        })?;
                        out.push(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER));
                    }
                    c @ ('"' | '\\' | '/') => out.push(c),
                    c => return Err(ParseError::BadEscape(c)),
                },
                c => out.push(c),
            }
        }
    }

    fn array(&mut self) -> Result<Json> {
        self.expect('[')?;
        let mut items = vec![];
        self.skip_space();
        if self.chars.peek() == Some(&']') {
            self.bump()?;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.value()?);
            self.skip_space();
            let at = self.pos;
            match self.bump()? {
                ',' => continue,
                ']' => break Ok(Json::Array(items)),
                found => break Err(ParseError::UnexpectedChar { found, at }),
            }
        }
    }

    fn object(&mut self) -> Result<Json> {
        self.expect('{')?;
        let mut map = BTreeMap::new();
        self.skip_space();
        if let Some('}') = self.chars.peek() {
            self.bump()?;
            return Ok(Json::Object(map));
        }
        loop {
            self.skip_space();
            let key = self.string()?;
            self.skip_space();
            self.expect(':')?;
            map.insert(key, self.value()?);
            self.skip_space();
            let at = self.pos;
            match self.bump()? {
                ',' => {}
                '}' => return Ok(Json::Object(map)),
                found => return Err(ParseError::UnexpectedChar { found, at }),
            }
        }
    }
}

impl FromStr for Json {
    type Err = ParseError;
    fn from_str(s: &str) -> Result<Json> {
        let mut p = Parser::new(s);
        let v = p.value()?;
        p.skip_space();
        if p.chars.peek().is_some() { Err(ParseError::Trailing(p.pos)) } else { Ok(v) }
    }
}

impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fn quoted(s: &str, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("\"")?;
            for c in s.chars() {
                match c {
                    '"' => f.write_str("\\\"")?,
                    '\\' => f.write_str("\\\\")?,
                    '\n' => f.write_str("\\n")?,
                    c if c.is_control() => write!(f, "\\u{:04x}", c as u32)?,
                    c => write!(f, "{c}")?,
                }
            }
            f.write_str("\"")
        }
        match self {
            Json::Null => f.write_str("null"),
            Json::Bool(b) => b.fmt(f),
            Json::Number(n) => n.fmt(f),
            Json::String(s) => quoted(s, f),
            Json::Array(items) => {
                f.write_str("[")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 { f.write_str(",")?; }
                    item.fmt(f)?;
                }
                f.write_str("]")
            }
            Json::Object(map) => {
                f.write_str("{")?;
                for (i, (k, v)) in map.iter().enumerate() {
                    if i > 0 { f.write_str(",")?; }
                    quoted(k, f)?;
                    write!(f, ":{v}")?;
                }
                f.write_str("}")
            }
        }
    }
}

static NULL: Json = Json::Null;
impl Index<&str> for Json {
    type Output = Json;
    fn index(&self, key: &str) -> &Json {
        match self { Json::Object(m) => m.get(key).unwrap_or(&NULL), _ => &NULL }
    }
}
impl Index<usize> for Json {
    type Output = Json;
    fn index(&self, i: usize) -> &Json {
        match self { Json::Array(a) => a.get(i).unwrap_or(&NULL), _ => &NULL }
    }
}
impl From<f64> for Json { fn from(n: f64) -> Self { Json::Number(n) } }
impl From<&str> for Json { fn from(s: &str) -> Self { Json::String(s.to_owned()) } }
impl<T: Into<Json>> From<Vec<T>> for Json { fn from(v: Vec<T>) -> Self { Json::Array(v.into_iter().map(Into::into).collect()) } }

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let text = r#" { "name": "Tovi", "tags": ["fast", "small\n", "\u00e9"], "size": 12.50, "nested": {"ok": true, "none": null, "n": [1, -2e3, []]} } "#;
    let v: Json = text.parse()?;
    println!("{v}");
    println!("{} {} {}", v["name"], v["nested"]["n"][1], v["missing"]["deep"]);
    assert_eq!(v.to_string().parse::<Json>()?, v);
    for bad in ["", "[1, 2", "[1 2]", "{\"a\" 1}", "tru", "1.2.3", "\"\\q\"", "[] x"] {
        match bad.parse::<Json>() {
            Ok(v) => println!("{bad:>10} => {v:?}"),
            Err(e) => println!("{bad:>10} => {e}"),
        }
    }
    let made = Json::Object([("list".to_string(), Json::from(vec![1.0, 2.5])), ("who".to_string(), "me".into())].into_iter().collect());
    println!("{made} {made:?}");
    Ok(())
}
