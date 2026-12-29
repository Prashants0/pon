#[derive(Debug, PartialEq)]
enum TokKind {
    Ident(String),
    Keyword(&'static str),
    Int(i64),
    Float(f64),
    Str(String),
    Punct(&'static str),
}

#[derive(Debug)]
struct SpanToken {
    kind: TokKind,
    line: usize,
    col: usize,
}

struct Lexer<'a> {
    src: &'a [u8],
    pos: usize,
    line: usize,
    col: usize,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str) -> Self {
        Self { src: src.as_bytes(), pos: 0, line: 1, col: 1 }
    }

    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn peek2(&self) -> Option<u8> {
        self.src.get(self.pos + 1).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        if b == b'\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(b)
    }

    fn skip_trivia(&mut self) {
        loop {
            while let Some(b) = self.peek() {
                if b.is_ascii_whitespace() {
                    self.bump();
                } else {
                    break;
                }
            }
            if self.peek() == Some(b'/') && self.peek2() == Some(b'/') {
                while let Some(b) = self.bump() {
                    if b == b'\n' {
                        break;
                    }
                }
                continue;
            }
            if self.peek() == Some(b'/') && self.peek2() == Some(b'*') {
                self.bump();
                self.bump();
                while let Some(b) = self.bump() {
                    if b == b'*' && self.peek() == Some(b'/') {
                        self.bump();
                        break;
                    }
                }
                continue;
            }
            break;
        }
    }

    fn lex_all(&mut self) -> Result<Vec<SpanToken>, String> {
        let mut out = Vec::new();
        loop {
            self.skip_trivia();
            let Some(b) = self.peek() else { break };
            let (line, col) = (self.line, self.col);

            let kind = if b.is_ascii_alphabetic() || b == b'_' {
                let start = self.pos;
                while let Some(c) = self.peek() {
                    if c.is_ascii_alphanumeric() || c == b'_' {
                        self.bump();
                    } else {
                        break;
                    }
                }
                let word = std::str::from_utf8(&self.src[start..self.pos]).unwrap();
                match word {
                    "fn" => TokKind::Keyword("fn"),
                    "let" => TokKind::Keyword("let"),
                    "if" => TokKind::Keyword("if"),
                    "else" => TokKind::Keyword("else"),
                    "return" => TokKind::Keyword("return"),
                    "while" => TokKind::Keyword("while"),
                    _ => TokKind::Ident(word.to_string()),
                }
            } else if b.is_ascii_digit() {
                let start = self.pos;
                let mut is_float = false;
                if b == b'0' && matches!(self.peek2(), Some(b'x' | b'X')) {
                    self.bump();
                    self.bump();
                    let hex_start = self.pos;
                    while let Some(c) = self.peek() {
                        if c.is_ascii_hexdigit() { self.bump(); } else { break; }
                    }
                    let hs = std::str::from_utf8(&self.src[hex_start..self.pos]).unwrap();
                    TokKind::Int(i64::from_str_radix(hs, 16).map_err(|e| e.to_string())?)
                } else {
                    while let Some(c) = self.peek() {
                        if c.is_ascii_digit() {
                            self.bump();
                        } else if c == b'.' && !is_float && self.peek2().is_some_and(|n| n.is_ascii_digit()) {
                            is_float = true;
                            self.bump();
                        } else {
                            break;
                        }
                    }
                    let ns = std::str::from_utf8(&self.src[start..self.pos]).unwrap();
                    if is_float {
                        TokKind::Float(ns.parse().map_err(|_| format!("bad float {ns}"))?)
                    } else {
                        TokKind::Int(ns.parse().map_err(|_| format!("bad int {ns}"))?)
                    }
                }
            } else if b == b'"' {
                self.bump();
                let mut s = String::new();
                while let Some(c) = self.bump() {
                    if c == b'"' {
                        break;
                    }
                    if c == b'\\' {
                        match self.bump() {
                            Some(b'n') => s.push('\n'),
                            Some(b't') => s.push('\t'),
                            Some(b'"') => s.push('"'),
                            Some(b'\\') => s.push('\\'),
                            other => return Err(format!("bad escape {other:?}")),
                        }
                    } else {
                        s.push(c as char);
                    }
                }
                TokKind::Str(s)
            } else {
                let two = self.peek2();
                let punct = match (b, two) {
                    (b'=', Some(b'=')) => { self.bump(); self.bump(); "==" }
                    (b'!', Some(b'=')) => { self.bump(); self.bump(); "!=" }
                    (b'<', Some(b'=')) => { self.bump(); self.bump(); "<=" }
                    (b'>', Some(b'=')) => { self.bump(); self.bump(); ">=" }
                    (b'-', Some(b'>')) => { self.bump(); self.bump(); "->" }
                    (b'+', _) => { self.bump(); "+" }
                    (b'-', _) => { self.bump(); "-" }
                    (b'*', _) => { self.bump(); "*" }
                    (b'/', _) => { self.bump(); "/" }
                    (b'=', _) => { self.bump(); "=" }
                    (b'(', _) => { self.bump(); "(" }
                    (b')', _) => { self.bump(); ")" }
                    (b'{', _) => { self.bump(); "{" }
                    (b'}', _) => { self.bump(); "}" }
                    (b';', _) => { self.bump(); ";" }
                    (b',', _) => { self.bump(); "," }
                    _ => return Err(format!("unexpected char '{}' at {line}:{col}", b as char)),
                };
                TokKind::Punct(punct)
            };
            out.push(SpanToken { kind, line, col });
        }
        Ok(out)
    }
}

fn main() {
    let code = r#"
// compute factorial
fn fact(n) {
    /* base case */
    if n <= 1 { return 1; }
    let hex = 0x2a;
    let pi = 3.14;
    let msg = "ok\t\"done\"";
    return n * fact(n - 1);
}
"#;
    let tokens = Lexer::new(code).lex_all().expect("lex ok");
    println!("token count = {}", tokens.len());
    for t in &tokens {
        println!("{}:{}: {:?}", t.line, t.col, t.kind);
    }
}
