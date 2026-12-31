// A JSON reader with error positions, a pretty printer, and queries by path such as `users[1].name`.
use std::collections::BTreeMap;
use std::fmt::{self, Write as _};

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

#[derive(Debug, PartialEq)]
struct ParseError {
    line: usize,
    column: usize,
    kind: ErrorKind,
}

#[derive(Debug, PartialEq)]
enum ErrorKind {
    UnexpectedEnd,
    Unexpected(char),
    BadNumber(String),
    BadEscape(char),
    Expected(&'static str),
    Trailing,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: ", self.line, self.column)?;
        match &self.kind {
            ErrorKind::UnexpectedEnd => f.write_str("the text ends too early"),
            ErrorKind::Unexpected(c) => write!(f, "unexpected {c:?}"),
            ErrorKind::BadNumber(s) => write!(f, "`{s}` is not a number"),
            ErrorKind::BadEscape(c) => write!(f, "unknown escape `\\{c}`"),
            ErrorKind::Expected(what) => write!(f, "expected {what}"),
            ErrorKind::Trailing => f.write_str("something follows the value"),
        }
    }
}

struct Reader<'a> {
    text: &'a str,
    pos: usize,
}

type Parsed<T> = Result<T, ParseError>;

impl<'a> Reader<'a> {
    fn new(text: &'a str) -> Self {
        Reader { text, pos: 0 }
    }

    fn error<T>(&self, kind: ErrorKind) -> Parsed<T> {
        let before = &self.text[..self.pos];
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
        Err(ParseError { line, column, kind })
    }

    fn peek(&self) -> Option<char> {
        self.text[self.pos..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn skip_space(&mut self) {
        while matches!(self.peek(), Some(c) if c.is_whitespace()) {
            self.bump();
        }
    }

    fn expect(&mut self, c: char, what: &'static str) -> Parsed<()> {
        if self.peek() == Some(c) {
            self.bump();
            Ok(())
        } else {
            self.error(ErrorKind::Expected(what))
        }
    }

    fn word(&mut self, word: &str, value: Json) -> Parsed<Json> {
        if self.text[self.pos..].starts_with(word) {
            self.pos += word.len();
            Ok(value)
        } else {
            self.error(ErrorKind::Expected("null, true or false"))
        }
    }

    fn value(&mut self) -> Parsed<Json> {
        self.skip_space();
        match self.peek() {
            None => self.error(ErrorKind::UnexpectedEnd),
            Some('n') => self.word("null", Json::Null),
            Some('t') => self.word("true", Json::Bool(true)),
            Some('f') => self.word("false", Json::Bool(false)),
            Some('"') => self.text().map(Json::Text),
            Some('[') => self.list(),
            Some('{') => self.object(),
            Some(c) if c == '-' || c.is_ascii_digit() => self.number(),
            Some(c) => self.error(ErrorKind::Unexpected(c)),
        }
    }

    fn number(&mut self) -> Parsed<Json> {
        let start = self.pos;
        while matches!(self.peek(), Some(c) if c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E')) {
            self.bump();
        }
        let text = &self.text[start..self.pos];
        match text.parse::<f64>() {
            Ok(n) if n.is_finite() => Ok(Json::Number(n)),
            _ => {
                self.pos = start;
                self.error(ErrorKind::BadNumber(text.to_string()))
            }
        }
    }

    fn text(&mut self) -> Parsed<String> {
        self.expect('"', "a quote")?;
        let mut out = String::new();
        loop {
            match self.bump() {
                None => return self.error(ErrorKind::UnexpectedEnd),
                Some('"') => return Ok(out),
                Some('\\') => match self.bump() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(c @ ('"' | '\\' | '/')) => out.push(c),
                    Some('u') => {
                        let hex = self.text.get(self.pos..self.pos + 4).unwrap_or("");
                        match u32::from_str_radix(hex, 16).ok().and_then(char::from_u32) {
                            Some(c) => {
                                out.push(c);
                                self.pos += 4;
                            }
                            None => return self.error(ErrorKind::BadEscape('u')),
                        }
                    }
                    Some(c) => return self.error(ErrorKind::BadEscape(c)),
                    None => return self.error(ErrorKind::UnexpectedEnd),
                },
                Some(c) => out.push(c),
            }
        }
    }

    fn list(&mut self) -> Parsed<Json> {
        self.expect('[', "`[`")?;
        let mut items = Vec::new();
        self.skip_space();
        if self.peek() == Some(']') {
            self.bump();
            return Ok(Json::List(items));
        }
        loop {
            items.push(self.value()?);
            self.skip_space();
            match self.bump() {
                Some(',') => continue,
                Some(']') => return Ok(Json::List(items)),
                Some(_) => {
                    self.pos -= 1;
                    return self.error(ErrorKind::Expected("`,` or `]`"));
                }
                None => return self.error(ErrorKind::UnexpectedEnd),
            }
        }
    }

    fn object(&mut self) -> Parsed<Json> {
        self.expect('{', "`{`")?;
        let mut map = BTreeMap::new();
        self.skip_space();
        if self.peek() == Some('}') {
            self.bump();
            return Ok(Json::Object(map));
        }
        loop {
            self.skip_space();
            let key = self.text()?;
            self.skip_space();
            self.expect(':', "`:`")?;
            let value = self.value()?;
            map.insert(key, value);
            self.skip_space();
            match self.bump() {
                Some(',') => continue,
                Some('}') => return Ok(Json::Object(map)),
                Some(_) => {
                    self.pos -= 1;
                    return self.error(ErrorKind::Expected("`,` or `}`"));
                }
                None => return self.error(ErrorKind::UnexpectedEnd),
            }
        }
    }
}

impl std::str::FromStr for Json {
    type Err = ParseError;
    fn from_str(s: &str) -> Result<Json, ParseError> {
        let mut reader = Reader::new(s);
        let value = reader.value()?;
        reader.skip_space();
        if reader.pos < s.len() {
            return reader.error(ErrorKind::Trailing);
        }
        Ok(value)
    }
}

fn quote(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => write!(out, "\\u{:04x}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
    out.push('"');
}

impl Json {
    fn write(&self, out: &mut String, indent: Option<usize>, depth: usize) {
        let newline = |out: &mut String, depth: usize| {
            if let Some(n) = indent {
                out.push('\n');
                out.push_str(&" ".repeat(n * depth));
            }
        };
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Number(n) => write!(out, "{n}").unwrap(),
            Json::Text(t) => quote(t, out),
            Json::List(items) if items.is_empty() => out.push_str("[]"),
            Json::Object(map) if map.is_empty() => out.push_str("{}"),
            Json::List(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    newline(out, depth + 1);
                    item.write(out, indent, depth + 1);
                }
                newline(out, depth);
                out.push(']');
            }
            Json::Object(map) => {
                out.push('{');
                for (i, (key, value)) in map.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    newline(out, depth + 1);
                    quote(key, out);
                    out.push_str(if indent.is_some() { ": " } else { ":" });
                    value.write(out, indent, depth + 1);
                }
                newline(out, depth);
                out.push('}');
            }
        }
    }

    fn pretty(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, Some(2), 0);
        out
    }

    /// `a.b[2].c`
    fn at(&self, path: &str) -> Option<&Json> {
        let mut current = self;
        for part in path.split('.').filter(|p| !p.is_empty()) {
            let (name, indexes) = match part.find('[') {
                Some(i) => (&part[..i], &part[i..]),
                None => (part, ""),
            };
            if !name.is_empty() {
                current = match current {
                    Json::Object(map) => map.get(name)?,
                    _ => return None,
                };
            }
            for index in indexes.split(['[', ']']).filter(|s| !s.is_empty()) {
                let i: usize = index.parse().ok()?;
                current = match current {
                    Json::List(items) => items.get(i)?,
                    _ => return None,
                };
            }
        }
        Some(current)
    }

    fn depth(&self) -> usize {
        match self {
            Json::List(items) => 1 + items.iter().map(Json::depth).max().unwrap_or(0),
            Json::Object(map) => 1 + map.values().map(Json::depth).max().unwrap_or(0),
            _ => 0,
        }
    }
}

impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        self.write(&mut out, None, 0);
        f.write_str(&out)
    }
}

const DOC: &str = r#"{
  "service": "billing", "version": 3, "ratio": -0.125e1,
  "users": [
    {"name": "Ada", "roles": ["admin", "dev"], "active": true},
    {"name": "Gr\u00fcn \"the\" second\n", "roles": [], "active": false, "manager": null}
  ],
  "limits": {"depth": {"max": 12, "soft": [1, 2.5, 1e3]}, "empty": {}}
}"#;

fn main() {
    let doc: Json = match DOC.parse() {
        Ok(d) => d,
        Err(e) => {
            println!("error {e}");
            return;
        }
    };
    println!("{}", doc.pretty());
    println!("compact: {doc}");
    println!("depth: {}", doc.depth());
    for path in ["service", "users[0].roles[1]", "users[1].name", "limits.depth.soft[2]", "users[2]", "limits.empty", "version.x", "users[1].manager"] {
        match doc.at(path) {
            Some(v) => println!("{path:<22} = {v}"),
            None => println!("{path:<22} is not there"),
        }
    }
    let again: Json = doc.to_string().parse().expect("what was written can be read");
    println!("round trip equal: {}", again == doc);

    let broken = ["", "[1, 2", "{\"a\" 1}", "[1,]", "{\"a\": tru}", "\"abc\\q\"", "[1] x", "{\"n\": 1.2.3}", "[\n  1,\n  \"two\",\n  @\n]", "\"\\u12\""];
    for text in broken {
        match text.parse::<Json>() {
            Ok(v) => println!("ok: {v}"),
            Err(e) => println!("error {e}"),
        }
    }
}
