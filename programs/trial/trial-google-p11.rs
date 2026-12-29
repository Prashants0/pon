enum Json { Null, Bool(bool), Num(f64), Str(String), Arr(Vec<Json>), Obj(Vec<(String, Json)>) }

struct Parser<'a> { bytes: &'a [u8], pos: usize }

impl<'a> Parser<'a> {
    fn peek(&mut self) -> Option<u8> {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
        self.bytes.get(self.pos).copied()
    }

    fn value(&mut self) -> Result<Json, String> {
        match self.peek() {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => self.string().map(Json::Str),
            Some(b't') => self.literal("true", Json::Bool(true)),
            Some(b'f') => self.literal("false", Json::Bool(false)),
            Some(b'n') => self.literal("null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(ch) => Err(format!("unexpected '{}' at {}", ch as char, self.pos)),
            None => Err("unexpected end of input".into()),
        }
    }

    fn literal(&mut self, lit: &str, val: Json) -> Result<Json, String> {
        if self.bytes[self.pos..].starts_with(lit.as_bytes()) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("expected '{lit}' at {}", self.pos))
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' if self.pos < self.bytes.len() => {
                    let esc = self.bytes[self.pos];
                    self.pos += 1;
                    out.push(match esc {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'n' => '\n',
                        b't' => '\t',
                        other => return Err(format!("bad escape \\{}", other as char)),
                    });
                }
                other => out.push(other as char),
            }
        }
        Err("unterminated string".into())
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
        {
            self.pos += 1;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|e| e.to_string())?;
        s.parse::<f64>().map(Json::Num).map_err(|_| format!("bad number '{s}'"))
    }

    fn array(&mut self) -> Result<Json, String> {
        self.pos += 1;
        let mut items = Vec::new();
        if self.peek() == Some(b']') { self.pos += 1; return Ok(Json::Arr(items)); }
        loop {
            items.push(self.value()?);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => { self.pos += 1; return Ok(Json::Arr(items)); }
                _ => return Err(format!("expected ',' or ']' at {}", self.pos)),
            }
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.pos += 1;
        let mut pairs = Vec::new();
        if self.peek() == Some(b'}') { self.pos += 1; return Ok(Json::Obj(pairs)); }
        loop {
            if self.peek() != Some(b'"') { return Err(format!("expected key at {}", self.pos)); }
            let key = self.string()?;
            if self.peek() != Some(b':') { return Err(format!("expected ':' at {}", self.pos)); }
            self.pos += 1;
            pairs.push((key, self.value()?));
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => { self.pos += 1; return Ok(Json::Obj(pairs)); }
                _ => return Err(format!("expected ',' or '}}' at {}", self.pos)),
            }
        }
    }
}

impl Json {
    fn get_path(&self, path: &str) -> Option<&Json> {
        let mut cur = self;
        for part in path.split('.') {
            cur = match cur {
                Json::Obj(pairs) => pairs.iter().find(|(k, _)| k == part).map(|(_, v)| v)?,
                Json::Arr(items) => items.get(part.parse::<usize>().ok()?)?,
                _ => return None,
            };
        }
        Some(cur)
    }

    fn pretty(&self, level: usize) -> String {
        let (pad, child) = ("  ".repeat(level), "  ".repeat(level + 1));
        match self {
            Json::Null => "null".into(),
            Json::Bool(b) => b.to_string(),
            Json::Num(n) if n.fract() == 0.0 => format!("{}", *n as i64),
            Json::Num(n) => format!("{n}"),
            Json::Str(s) => format!("\"{s}\""),
            Json::Arr(xs) if xs.is_empty() => "[]".into(),
            Json::Arr(xs) => format!("[\n{}\n{pad}]", xs.iter().map(|v| format!("{child}{}", v.pretty(level + 1))).collect::<Vec<_>>().join(",\n")),
            Json::Obj(ps) if ps.is_empty() => "{}".into(),
            Json::Obj(ps) => format!("{{\n{}\n{pad}}}", ps.iter().map(|(k, v)| format!("{child}\"{k}\": {}", v.pretty(level + 1))).collect::<Vec<_>>().join(",\n")),
        }
    }
}

fn main() {
    let raw = r#"{"service":{"name":"ledger-api","replicas":3,"ports":[8080,8443,9090],"tls":true},"owners":[{"name":"Nadia","role":"lead"},{"name":"Devon","role":"ops"}],"deprecation":null}"#;
    let doc = Parser { bytes: raw.as_bytes(), pos: 0 }.value().expect("valid json");

    println!("Formatted JSON:\n{}\n\nPath Lookups:", doc.pretty(0));
    for path in ["service.name", "service.ports.2", "owners.1.name", "service.tls", "deprecation", "owners.5.name"] {
        match doc.get_path(path) {
            Some(val) => println!("  {path:<16} => {}", val.pretty(0)),
            None => println!("  {path:<16} => <not found>"),
        }
    }
}
