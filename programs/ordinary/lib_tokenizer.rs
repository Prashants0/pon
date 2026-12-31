use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::{self, Write as _};
use std::iter::Peekable;
use std::rc::Rc;
use std::str::CharIndices;

#[derive(Debug, Clone, PartialEq)]
enum Tok<'s> { Num(f64), Str(Cow<'s, str>), Name(&'s str), Op(&'static str), Open, Close, Comma, Eof }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span { from: usize, to: usize }

#[derive(Debug)]
struct SyntaxError { at: Span, what: String }
impl fmt::Display for SyntaxError { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}..{}: {}", self.at.from, self.at.to, self.what) } }
impl std::error::Error for SyntaxError {}
type Result<T> = std::result::Result<T, SyntaxError>;

struct Lexer<'s> { src: &'s str, chars: Peekable<CharIndices<'s>> }
impl<'s> Lexer<'s> {
    fn new(src: &'s str) -> Self { Lexer { src, chars: src.char_indices().peekable() } }
    fn eat_while(&mut self, mut f: impl FnMut(char) -> bool) -> usize {
        while self.chars.next_if(|&(_, c)| f(c)).is_some() {}
        self.chars.peek().map_or(self.src.len(), |p| p.0)
    }
    fn string(&mut self, from: usize) -> Result<Tok<'s>> {
        let mut owned: Option<String> = None;
        loop {
            match self.chars.next() {
                None => return Err(SyntaxError { at: Span { from, to: self.src.len() }, what: "string without an end".into() }),
                Some((i, '"')) => return Ok(Tok::Str(match owned { Some(s) => Cow::Owned(s), None => Cow::Borrowed(&self.src[from + 1..i]) })),
                Some((i, '\\')) => {
                    let s = owned.get_or_insert_with(|| self.src[from + 1..i].to_string());
                    match self.chars.next() {
                        Some((_, 'n')) => s.push('\n'),
                        Some((_, 't')) => s.push('\t'),
                        Some((_, 'u')) => {
                            let hex: String = self.chars.by_ref().take(4).map(|p| p.1).collect();
                            s.push(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).unwrap_or(char::REPLACEMENT_CHARACTER));
                        }
                        Some((_, c)) => s.push(c),
                        None => continue,
                    }
                }
                Some((_, c)) => if let Some(s) = &mut owned { s.push(c) },
            }
        }
    }
}
impl<'s> Iterator for Lexer<'s> {
    type Item = Result<(Tok<'s>, Span)>;
    fn next(&mut self) -> Option<Self::Item> {
        self.eat_while(char::is_whitespace);
        let (from, c) = self.chars.next()?;
        let tok = match c {
            '0'..='9' | '.' => { let to = self.eat_while(|c| c.is_ascii_digit() || c == '.' || c == 'e'); match self.src[from..to].parse() { Ok(n) => Ok(Tok::Num(n)), Err(e) => Err(SyntaxError { at: Span { from, to }, what: format!("{e}: {:?}", &self.src[from..to]) }) } }
            c if c.is_alphabetic() || c == '_' => { let to = self.eat_while(|c| c.is_alphanumeric() || c == '_'); Ok(Tok::Name(&self.src[from..to])) }
            '"' => self.string(from),
            '(' => Ok(Tok::Open), ')' => Ok(Tok::Close), ',' => Ok(Tok::Comma),
            _ => {
                const OPS: [&str; 12] = ["==", "!=", "<=", ">=", "&&", "||", "+", "-", "*", "/", "<", ">"];
                match OPS.iter().find(|o| self.src[from..].starts_with(**o)) {
                    Some(o) => { for _ in 1..o.len() { self.chars.next(); } Ok(Tok::Op(o)) }
                    None => Err(SyntaxError { at: Span { from, to: from + c.len_utf8() }, what: format!("unexpected {c:?} (U+{:04X})", c as u32) }),
                }
            }
        };
        let to = self.chars.peek().map_or(self.src.len(), |p| p.0);
        Some(tok.map(|t| (t, Span { from, to })))
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Val { Num(f64), Text(Rc<str>), Bool(bool) }
impl fmt::Display for Val { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { match self { Val::Num(n) => write!(f, "{n}"), Val::Text(t) => f.write_str(t), Val::Bool(b) => write!(f, "{b}") } } }
#[derive(Debug)]
enum Expr<'s> { Lit(Val), Var(&'s str), Un(Box<Expr<'s>>), Bin(&'static str, Box<[Expr<'s>; 2]>), Call(&'s str, Vec<Expr<'s>>) }

struct Parser<'s> { toks: Vec<(Tok<'s>, Span)>, at: usize }
impl<'s> Parser<'s> {
    fn parse(src: &'s str) -> Result<Expr<'s>> {
        let mut toks = Lexer::new(src).collect::<Result<Vec<_>>>()?;
        toks.push((Tok::Eof, Span { from: src.len(), to: src.len() }));
        let mut p = Parser { toks, at: 0 };
        let e = p.expr(0)?;
        if *p.peek() != Tok::Eof { return p.fail("the end") }
        Ok(e)
    }
    fn peek(&self) -> &Tok<'s> { &self.toks[self.at].0 }
    fn next(&mut self) -> Tok<'s> { let t = self.toks[self.at].0.clone(); self.at = (self.at + 1).min(self.toks.len() - 1); t }
    fn fail<T>(&self, want: &str) -> Result<T> { Err(SyntaxError { at: self.toks[self.at].1, what: format!("expected {want}, found {:?}", self.peek()) }) }
    fn expr(&mut self, least: u8) -> Result<Expr<'s>> {
        let mut left = match self.next() {
            Tok::Num(n) => Expr::Lit(Val::Num(n)),
            Tok::Str(s) => Expr::Lit(Val::Text(s.into())),
            Tok::Name("true") => Expr::Lit(Val::Bool(true)),
            Tok::Name(n) if *self.peek() == Tok::Open => {
                self.next();
                let mut args = vec![];
                while *self.peek() != Tok::Close { args.push(self.expr(0)?); if *self.peek() == Tok::Comma { self.next(); } else if *self.peek() != Tok::Close { return self.fail("`,` or `)`") } }
                self.next();
                Expr::Call(n, args)
            }
            Tok::Name(n) => Expr::Var(n),
            Tok::Op("-") => Expr::Un(self.expr(9)?.into()),
            Tok::Open => { let e = self.expr(0)?; if self.next() != Tok::Close { self.at -= 1; return self.fail("`)`") } e }
            _ => { self.at -= (self.at > 0 && self.at < self.toks.len() - 1) as usize; return self.fail("an expression") }
        };
        while let Tok::Op(op) = *self.peek() {
            let power = match op { "||" => 1, "&&" => 2, "==" | "!=" => 3, "<" | ">" | "<=" | ">=" => 4, "+" | "-" => 5, _ => 6 };
            if power <= least { break }
            self.next();
            left = Expr::Bin(op, Box::new([left, self.expr(power)?]));
        }
        Ok(left)
    }
}
type Fun = Box<dyn Fn(&[Val]) -> std::result::Result<Val, String>>;
struct Env<'e> { vars: HashMap<&'e str, Val>, funs: HashMap<&'e str, Fun> }
impl Env<'_> {
    fn eval(&self, e: &Expr) -> std::result::Result<Val, String> {
        Ok(match e {
            Expr::Lit(v) => v.clone(),
            Expr::Var(n) => self.vars.get(n).cloned().ok_or(format!("unknown variable {n}"))?,
            Expr::Un(e) => match self.eval(e)? { Val::Num(n) => Val::Num(-n), v => return Err(format!("cannot negate {v}")) },
            Expr::Call(n, args) => { let args: std::result::Result<Vec<_>, _> = args.iter().map(|a| self.eval(a)).collect(); self.funs.get(n).ok_or_else(|| format!("unknown function {n}"))?(&args?)? }
            Expr::Bin(op, sides) => {
                let [a, b] = &**sides;
                match (*op, self.eval(a)?, self.eval(b)?) {
                    ("+", Val::Num(a), Val::Num(b)) => Val::Num(a + b), ("-", Val::Num(a), Val::Num(b)) => Val::Num(a - b), ("*", Val::Num(a), Val::Num(b)) => Val::Num(a * b),
                    ("/", Val::Num(_), Val::Num(0.0)) => return Err("division by zero".to_string()), ("/", Val::Num(a), Val::Num(b)) => Val::Num(a / b),
                    ("+", Val::Text(a), b) => { let mut s = a.to_string(); write!(s, "{b}").unwrap(); Val::Text(s.into()) }
                    ("<", Val::Num(a), Val::Num(b)) => Val::Bool(a < b), (">", Val::Num(a), Val::Num(b)) => Val::Bool(a > b),
                    ("==", a, b) => Val::Bool(a == b), ("!=", a, b) => Val::Bool(a != b),
                    ("&&", Val::Bool(a), Val::Bool(b)) => Val::Bool(a && b), ("||", Val::Bool(a), Val::Bool(b)) => Val::Bool(a || b),
                    (op, a, b) => return Err(format!("{a:?} {op} {b:?} means nothing")),
                }
            }
        })
    }
}
fn main() {
    let mut env = Env { vars: HashMap::from([("pi", Val::Num(std::f64::consts::PI)), ("name", Val::Text("Tovi".into()))]), funs: HashMap::new() };
    env.funs.insert("max", Box::new(|a| a.iter().map(|v| if let Val::Num(n) = v { Ok(*n) } else { Err(format!("{v} is no number")) }).try_fold(f64::MIN, |m, n| n.map(|n| m.max(n))).map(Val::Num)));
    let prefix = String::from("<"); env.funs.insert("tag", Box::new(move |a| Ok(Val::Text(format!("{prefix}{}>", a.iter().map(ToString::to_string).collect::<Vec<_>>().join("|")).into()))));
    for src in ["1 + 2 * 3 - -4", "(1 + 2) * 3 / 2", "max(1, 2.5e1, pi) > 24 && true", "\"a\\tb\\u00e9\" + name + 1.50", "tag(1, \"x y\", 2 < 1)", "1 / 0", "foo + 1", "max(1, \"z\")", "3 $ 4", "\"open", "(1 + 2", "1.2.3", "tag(1 2)", "", "1 +", "\"é\" == \"\\u00e9\"", "-name"] {
        match Parser::parse(src) { Ok(e) => println!("{src:<34} => {}", env.eval(&e).map_or_else(|e| format!("error: {e}"), |v| v.to_string())), Err(e) => println!("{src:<34} !! {e}") }
    }
    println!("{:?}", Parser::parse("f(x, -1) * 2"));
    println!("{:#?}", Lexer::new("a<=\"b\"").map(|t| t.map(|t| t.0)).collect::<Result<Vec<_>>>().unwrap());
}
