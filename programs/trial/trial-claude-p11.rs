//! A small JSON reader with lookup by path and indented output.

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// Follows a path such as `a.b.2`; numbers select items of a list.
    fn get(&self, path: &str) -> Option<&Json> {
        path.split('.').try_fold(self, |value, key| match value {
            Json::Object(members) => members.iter().find(|(name, _)| name == key).map(|(_, v)| v),
            Json::List(items) => items.get(key.parse::<usize>().ok()?),
            _ => None,
        })
    }

    fn indented(&self, depth: usize) -> String {
        match self {
            Json::Null => "null".to_string(),
            Json::Bool(b) => b.to_string(),
            Json::Number(n) => n.to_string(),
            Json::Text(s) => quoted(s),
            Json::List(items) => {
                let lines: Vec<String> = items.iter().map(|v| v.indented(depth + 1)).collect();
                block("[", &lines, "]", depth)
            }
            Json::Object(members) => {
                let line = |(k, v): &(String, Json)| format!("{}: {}", quoted(k), v.indented(depth + 1));
                block("{", &members.iter().map(line).collect::<Vec<_>>(), "}", depth)
            }
        }
    }
}

fn quoted(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
    format!("\"{escaped}\"")
}

fn block(open: &str, lines: &[String], close: &str, depth: usize) -> String {
    if lines.is_empty() {
        return format!("{open}{close}");
    }
    let outer = format!("\n{}", "  ".repeat(depth));
    let inner = format!("{outer}  ");
    format!("{open}{inner}{}{outer}{close}", lines.join(&format!(",{inner}")))
}

/// The position of a mistake and what is wrong there.
type ParseError = (usize, &'static str);

struct Parser<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn parse(text: &'a str) -> Result<Json, ParseError> {
        let mut parser = Parser { text, pos: 0 };
        let value = parser.value()?;
        if parser.rest().is_empty() { Ok(value) } else { parser.fail("extra text after the value") }
    }

    fn fail<T>(&self, message: &'static str) -> Result<T, ParseError> {
        Err((self.pos, message))
    }

    /// Skips white space and returns the text that is still unread.
    fn rest(&mut self) -> &'a str {
        let rest = self.text[self.pos..].trim_start();
        self.pos = self.text.len() - rest.len();
        rest
    }

    fn eat(&mut self, expected: &str) -> bool {
        let found = self.rest().starts_with(expected);
        if found {
            self.pos += expected.len();
        }
        found
    }

    fn value(&mut self) -> Result<Json, ParseError> {
        match self.rest().chars().next() {
            None => self.fail("a value is missing"),
            Some('"') => self.string().map(Json::Text),
            Some('-' | '0'..='9') => self.number(),
            Some('[') => self.sequence("[", "]", Self::value).map(Json::List),
            Some('{') => self.sequence("{", "}", Self::member).map(Json::Object),
            Some(_) if self.eat("null") => Ok(Json::Null),
            Some(_) if self.eat("true") => Ok(Json::Bool(true)),
            Some(_) if self.eat("false") => Ok(Json::Bool(false)),
            Some(_) => self.fail("this is not a value"),
        }
    }

    /// Reads items separated by commas between two brackets.
    fn sequence<T>(
        &mut self,
        open: &str,
        close: &str,
        item: fn(&mut Self) -> Result<T, ParseError>,
    ) -> Result<Vec<T>, ParseError> {
        let mut items = Vec::new();
        if self.eat(open) && self.eat(close) {
            return Ok(items);
        }
        loop {
            items.push(item(self)?);
            if self.eat(close) {
                return Ok(items);
            }
            if !self.eat(",") {
                return self.fail("expected a comma or a closing bracket");
            }
        }
    }

    fn member(&mut self) -> Result<(String, Json), ParseError> {
        let name = self.string()?;
        if self.eat(":") { Ok((name, self.value()?)) } else { self.fail("expected a colon") }
    }

    fn number(&mut self) -> Result<Json, ParseError> {
        let rest = self.rest();
        let end = rest.find(|c: char| !c.is_ascii_digit() && !"+-.eE".contains(c));
        let digits = &rest[..end.unwrap_or(rest.len())];
        let Ok(number) = digits.parse() else {
            return self.fail("this is not a number");
        };
        self.pos += digits.len();
        Ok(Json::Number(number))
    }

    fn string(&mut self) -> Result<String, ParseError> {
        if !self.eat("\"") {
            return self.fail("expected a text in quotes");
        }
        let mut result = String::new();
        let mut chars = self.text[self.pos..].chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => {
                    self.pos = self.text.len() - chars.as_str().len();
                    return Ok(result);
                }
                '\\' => match chars.next() {
                    Some('n') => result.push('\n'),
                    Some(c @ ('"' | '\\' | '/')) => result.push(c),
                    _ => return self.fail("unknown escape in this text"),
                },
                _ => result.push(c),
            }
        }
        self.fail("this text never ends")
    }
}

fn main() {
    let text = r#"{"name": "Weather \"North\"", "active": true, "limits": {"low": -12.5, "high": 3.1e1},
        "sensors": [{"id": 7, "tags": ["roof", "wind"]}, {"id": 9, "tags": []}], "owner": null}"#;

    match Parser::parse(text) {
        Ok(tree) => {
            println!("{}\n", tree.indented(0));
            for path in ["name", "limits.high", "sensors.0.tags.1", "sensors.1.tags", "sensors.5.id"] {
                match tree.get(path) {
                    Some(value) => println!("{path} = {}", value.indented(0)),
                    None => println!("{path} not found"),
                }
            }
        }
        Err((pos, message)) => println!("position {pos}: {message}"),
    }

    println!();
    for bad in ["[1, 2", "{\"a\" 1}", "[1, oops]", "\"open", "[1] 2", "\"\\q\"", "-", ""] {
        if let Err((pos, message)) = Parser::parse(bad) {
            println!("{bad:<10} position {pos}: {message}");
        }
    }
}
