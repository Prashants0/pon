use std::collections::BTreeMap;
use std::iter::Peekable;
use std::str::Chars;

#[derive(Debug)]
enum Json {
    Object(BTreeMap<String, Json>),
    Array(Vec<Json>),
    Text(String),
    Literal(String),
}

impl Json {
    fn lookup(&self, path: &str) -> Option<&Self> {
        path.split('.').try_fold(self, |node, key| match node {
            Self::Object(map) => map.get(key),
            Self::Array(items) => items.get(key.parse::<usize>().ok()?),
            _ => None,
        })
    }

    fn pretty(&self, depth: usize) -> String {
        let pad = "  ".repeat(depth);
        let (open, parts, close): (_, Vec<String>, _) = match self {
            Self::Text(s) => return format!("{s:?}"),
            Self::Literal(s) => return s.clone(),
            Self::Object(map) => (
                "{",
                map.iter()
                    .map(|(key, v)| format!("{key:?}: {}", v.pretty(depth + 1)))
                    .collect(),
                "}",
            ),
            Self::Array(items) => ("[", items.iter().map(|v| v.pretty(depth + 1)).collect(), "]"),
        };
        if parts.is_empty() {
            return format!("{open}{close}");
        }
        let body = parts.join(&format!(",\n{pad}  "));
        format!("{open}\n{pad}  {body}\n{pad}{close}")
    }
}

struct Reader<'a>(Peekable<Chars<'a>>);

impl Reader<'_> {
    fn space(&mut self) {
        while self
            .0
            .next_if(|c| matches!(c, ' ' | '\n' | '\r' | '\t'))
            .is_some()
        {}
    }

    fn take(&mut self, c: char) -> bool {
        self.space();
        self.0.next_if_eq(&c).is_some()
    }

    fn string(&mut self) -> Option<String> {
        self.take('"').then_some(())?;
        let mut s = String::new();
        loop {
            match self.0.next()? {
                '"' => return Some(s),
                '\\' => s.push(match self.0.next()? {
                    c @ ('"' | '\\' | '/') => c,
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    _ => return None,
                }),
                c if c < ' ' => return None,
                c => s.push(c),
            }
        }
    }

    fn value(&mut self) -> Option<Json> {
        if self.take('{') {
            let mut map = BTreeMap::new();
            if !self.take('}') {
                loop {
                    let key = self.string()?;
                    self.take(':').then_some(())?;
                    map.insert(key, self.value()?);
                    if self.take('}') {
                        break;
                    }
                    self.take(',').then_some(())?;
                }
            }
            return Some(Json::Object(map));
        }
        if self.take('[') {
            let mut items = Vec::new();
            if !self.take(']') {
                loop {
                    items.push(self.value()?);
                    if self.take(']') {
                        break;
                    }
                    self.take(',').then_some(())?;
                }
            }
            return Some(Json::Array(items));
        }
        if self.0.peek() == Some(&'"') {
            return self.string().map(Json::Text);
        }
        let mut word = String::new();
        while let Some(c) = self.0.next_if(|c| c.is_ascii_alphanumeric() || *c == '-') {
            word.push(c);
        }
        let digits = word.strip_prefix('-').unwrap_or(&word);
        let integer = !digits.is_empty()
            && digits.bytes().all(|b| b.is_ascii_digit())
            && (digits == "0" || !digits.starts_with('0'));
        (integer || matches!(word.as_str(), "true" | "false" | "null")).then_some(Json::Literal(word))
    }
}

fn main() {
    let input = r#"{"a":{"b":[3,-5,12],"active":true},"name":"Hill \"A\"","note":null}"#;
    let mut reader = Reader(input.chars().peekable());
    let tree = reader.value().expect("invalid JSON");
    reader.space();
    assert!(reader.0.next().is_none());
    println!("{}", tree.pretty(0));
    for path in ["a.b.2", "a.active", "name", "a.b.8"] {
        let result = tree.lookup(path).map(|v| v.pretty(0));
        println!("{path} = {}", result.as_deref().unwrap_or("missing"));
    }
}
