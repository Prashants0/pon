//! A tokenizer for a small language, with positions, on a peekable iterator.
use std::collections::BTreeMap;
use std::fmt;
use std::iter::Peekable;
use std::str::CharIndices;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Keyword { Let, Fn, If, Else, Return, While }
impl Keyword {
    const TABLE: &'static [(&'static str, Keyword)] = &[("let", Keyword::Let), ("fn", Keyword::Fn), ("if", Keyword::If), ("else", Keyword::Else), ("return", Keyword::Return), ("while", Keyword::While)];
    fn find(word: &str) -> Option<Keyword> { Self::TABLE.iter().find(|(w, _)| *w == word).map(|&(_, k)| k) }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind<'s> { Name(&'s str), Key(Keyword), Int(u64), Float(f64), Str(String), Char(char), Punct(&'s str), Comment(&'s str) }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pos { line: u32, col: u32 }
impl fmt::Display for Pos { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}:{}", self.line, self.col) } }

#[derive(Debug, Clone, PartialEq)]
pub struct Token<'s> { kind: Kind<'s>, pos: Pos, text: &'s str }

#[derive(Debug, PartialEq)]
pub enum LexError { Unknown(char, Pos), Unterminated(&'static str, Pos), Number(String, Pos) }
impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LexError::Unknown(c, p) => write!(f, "{p}: unknown character {c:?} (U+{:04X})", *c as u32),
            LexError::Unterminated(what, p) => write!(f, "{p}: {what} without end"),
            LexError::Number(text, p) => write!(f, "{p}: bad number {text}"),
        }
    }
}

pub struct Lexer<'s> { src: &'s str, chars: Peekable<CharIndices<'s>>, pos: Pos, done: bool }

impl<'s> Lexer<'s> {
    pub fn new(src: &'s str) -> Lexer<'s> { Lexer { src, chars: src.char_indices().peekable(), pos: Pos { line: 1, col: 1 }, done: false } }
    fn bump(&mut self) -> Option<char> {
        let (_, c) = self.chars.next()?;
        if c == '\n' { self.pos.line += 1; self.pos.col = 1; } else { self.pos.col += 1; }
        Some(c)
    }
    fn at(&mut self) -> usize { self.chars.peek().map_or(self.src.len(), |&(i, _)| i) }
    fn take_while(&mut self, mut f: impl FnMut(char) -> bool) { while self.chars.peek().is_some_and(|&(_, c)| f(c)) { self.bump(); } }
    fn token(&mut self) -> Option<Result<Token<'s>, LexError>> {
        self.take_while(char::is_whitespace);
        let pos = self.pos;
        let start = self.at();
        let c = self.bump()?;
        let kind = match c {
            'a'..='z' | 'A'..='Z' | '_' => {
                self.take_while(|c| c.is_ascii_alphanumeric() || c == '_');
                let word = &self.src[start..self.at()];
                Keyword::find(word).map_or(Kind::Name(word), Kind::Key)
            }
            '0' if matches!(self.chars.peek(), Some((_, 'x' | 'b'))) => {
                let radix = if self.bump() == Some('x') { 16 } else { 2 };
                self.take_while(|c| c.is_alphanumeric());
                let text = &self.src[start..self.at()];
                match u64::from_str_radix(&text[2..], radix) { Ok(n) => Kind::Int(n), Err(_) => return Some(Err(LexError::Number(text.into(), pos))) }
            }
            '0'..='9' => {
                let mut dots = 0;
                self.take_while(|c| { dots += (c == '.') as i32; c.is_ascii_digit() || c == '_' || c == '.' && dots == 1 });
                let text = self.src[start..self.at()].replace('_', "");
                if dots > 0 { text.parse().map(Kind::Float).ok()? } else { match text.parse() { Ok(n) => Kind::Int(n), Err(_) => return Some(Err(LexError::Number(text, pos))) } }
            }
            '"' => {
                let mut s = String::new();
                loop {
                    match self.bump() {
                        Some('"') => break Kind::Str(s),
                        Some('\\') => s.push(match self.bump() { Some('n') => '\n', Some(c) => c, None => return Some(Err(LexError::Unterminated("text", pos))) }),
                        Some(c) => s.push(c),
                        None => return Some(Err(LexError::Unterminated("text", pos))),
                    }
                }
            }
            '\'' => match (self.bump(), self.bump()) { (Some(c), Some('\'')) => Kind::Char(c), _ => return Some(Err(LexError::Unterminated("character", pos))) },
            '/' if self.chars.next_if(|(_, c)| *c == '/').is_some() => { self.take_while(|c| c != '\n'); Kind::Comment(self.src[start + 2..self.at()].trim()) }
            '=' | '<' | '>' | '!' | '-' => {
                if let Some(&(_, d @ ('=' | '>'))) = self.chars.peek() { if (d == '=') != (c == '-') { self.bump(); } }
                Kind::Punct(&self.src[start..self.at()])
            }
            '+' | '*' | '/' | '(' | ')' | '{' | '}' | ';' | ',' | ':' => Kind::Punct(&self.src[start..self.at()]),
            other => return Some(Err(LexError::Unknown(other, pos))),
        };
        let text = &self.src[start..self.at()];
        Some(Ok(Token { kind, pos, text }))
    }
}
impl<'s> Iterator for Lexer<'s> {
    type Item = Result<Token<'s>, LexError>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.done { return None }
        let t = self.token();
        self.done = !matches!(t, Some(Ok(_)));
        t
    }
}

const PROGRAM: &str = r#"// greatest divisor
fn gcd(a, b) -> int {
    while b != 0 { let t = b; b = a - b * 0x1F; }
    if a >= 1_000 { return "big\n\"one\""; } else { return 'é' <= 3.25; }
}"#;

fn main() {
    let tokens = Lexer::new(PROGRAM).collect::<Result<Vec<_>, _>>().unwrap_or_else(|e| panic!("{e}"));
    for line in tokens.chunk_by(|a, b| a.pos.line == b.pos.line) {
        println!("{:>2}: {}", line[0].pos.line, line.iter().map(|t| t.text).collect::<Vec<_>>().join("·"));
    }
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for t in &tokens {
        *kinds.entry(match t.kind { Kind::Name(_) => "name", Kind::Key(_) => "key", Kind::Int(_) | Kind::Float(_) => "number", Kind::Str(_) | Kind::Char(_) => "text", Kind::Punct(_) => "punct", Kind::Comment(_) => "comment" }).or_default() += 1;
    }
    println!("{kinds:?}");
    println!("{:?}", tokens.iter().filter(|t| !matches!(t.kind, Kind::Punct(_) | Kind::Name(_))).map(|t| (&t.kind, t.pos.to_string())).collect::<Vec<_>>());
    let last = tokens.last().unwrap();
    println!("{last:?}");
    for bad in ["let a = 5 € 3;", "x\n  = \"abc", "0b12", "99999999999999999999", "'ab'", "1.5.2"] {
        let results: Vec<_> = Lexer::new(bad).collect();
        match results.last() { Some(Err(e)) => println!("{} tokens, then {e}", results.len() - 1), other => println!("{other:?}") }
    }
}
