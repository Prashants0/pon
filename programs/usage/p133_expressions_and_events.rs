// Typical: expressions are read and calculated; tables and queues.
use std::collections::{BTreeMap, HashMap, BTreeSet, VecDeque, BinaryHeap};
use std::cmp::Reverse;
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq)]
enum Token { Num(f64), Ident(String), Op(char), LParen, RParen, Comma }

#[derive(Debug)]
enum ParseError { UnexpectedChar { ch: char, pos: usize }, UnexpectedEof, UnknownFunction(String), BadNumber(std::num::ParseFloatError) }
impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::UnexpectedChar { ch, pos } => write!(f, "unexpected {ch:?} at {pos}"),
            Self::UnexpectedEof => f.write_str("unexpected end"),
            Self::UnknownFunction(n) => write!(f, "unknown function `{n}`"),
            Self::BadNumber(e) => write!(f, "bad number: {e}"),
        }
    }
}
impl std::error::Error for ParseError { fn source(&self) -> Option<&(dyn std::error::Error + 'static)> { match self { Self::BadNumber(e) => Some(e), _ => None } } }
impl From<std::num::ParseFloatError> for ParseError { fn from(e: std::num::ParseFloatError) -> Self { ParseError::BadNumber(e) } }

struct Lexer<'a> { chars: std::iter::Peekable<std::str::CharIndices<'a>>, src: &'a str }
impl<'a> Lexer<'a> {
    fn new(src: &'a str) -> Self { Lexer { chars: src.char_indices().peekable(), src } }
    fn tokens(mut self) -> Result<Vec<Token>, ParseError> {
        let mut out = Vec::new();
        while let Some(&(i, c)) = self.chars.peek() {
            match c {
                c if c.is_whitespace() => { self.chars.next(); }
                '0'..='9' | '.' => {
                    let mut end = i;
                    while let Some((j, _)) = self.chars.next_if(|(_, c)| c.is_ascii_digit() || *c == '.') { end = j + 1; }
                    out.push(Token::Num(self.src[i..end].parse()?));
                }
                'a'..='z' | 'A'..='Z' | '_' => {
                    let s: String = std::iter::from_fn(|| self.chars.next_if(|(_, c)| c.is_alphanumeric() || *c == '_').map(|(_, c)| c)).collect();
                    out.push(Token::Ident(s));
                }
                '+' | '-' | '*' | '/' | '^' | '%' => { out.push(Token::Op(c)); self.chars.next(); }
                '(' => { out.push(Token::LParen); self.chars.next(); }
                ')' => { out.push(Token::RParen); self.chars.next(); }
                ',' => { out.push(Token::Comma); self.chars.next(); }
                ch => return Err(ParseError::UnexpectedChar { ch, pos: i }),
            }
        }
        Ok(out)
    }
}
type Func = Box<dyn Fn(&[f64]) -> f64>;
struct Env { vars: HashMap<String, f64>, funcs: BTreeMap<&'static str, Func> }
impl Default for Env {
    fn default() -> Self {
        let mut funcs: BTreeMap<&'static str, Func> = BTreeMap::new();
        funcs.insert("max", Box::new(|a| a.iter().copied().fold(f64::NEG_INFINITY, f64::max)));
        funcs.insert("sqrt", Box::new(|a| a[0].sqrt()));
        funcs.insert("sum", Box::new(|a| a.iter().sum()));
        Env { vars: HashMap::from([("pi".to_string(), std::f64::consts::PI), ("x".into(), 2.0)]), funcs }
    }
}
struct Parser<'e> { toks: VecDeque<Token>, env: &'e Env }
impl Parser<'_> {
    fn expr(&mut self, min: u8) -> Result<f64, ParseError> {
        let mut lhs = match self.toks.pop_front().ok_or(ParseError::UnexpectedEof)? {
            Token::Num(n) => n,
            Token::Op('-') => -self.expr(9)?,
            Token::LParen => { let v = self.expr(0)?; self.toks.pop_front(); v }
            Token::Ident(name) if self.toks.front() == Some(&Token::LParen) => {
                self.toks.pop_front();
                let mut args = vec![];
                while !matches!(self.toks.front(), Some(Token::RParen) | None) {
                    args.push(self.expr(0)?);
                    if let Some(Token::Comma) = self.toks.front() { self.toks.pop_front(); }
                }
                self.toks.pop_front();
                let f = self.env.funcs.get(name.as_str()).ok_or_else(|| ParseError::UnknownFunction(name.clone()))?;
                f(&args)
            }
            Token::Ident(name) => *self.env.vars.get(&name).unwrap_or(&f64::NAN),
            t => { eprintln!("odd {t:?}"); return Err(ParseError::UnexpectedEof) }
        };
        loop {
            let Some(Token::Op(op)) = self.toks.front() else { break };
            let op = *op;
            let (l, r) = match op { '+' | '-' => (1, 2), '*' | '/' | '%' => (3, 4), '^' => (8, 7), _ => unreachable!("{op}") };
            if l < min { break }
            self.toks.pop_front();
            let rhs = self.expr(r)?;
            lhs = match op { '+' => lhs + rhs, '-' => lhs - rhs, '*' => lhs * rhs, '/' => lhs / rhs, '%' => lhs % rhs, _ => lhs.powf(rhs) };
        }
        Ok(lhs)
    }
}
fn eval(s: &str, env: &Env) -> Result<f64, Box<dyn std::error::Error>> {
    let toks = Lexer::new(s).tokens()?;
    let mut p = Parser { toks: toks.into(), env };
    Ok(p.expr(0)?)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Level { Low = 1, Mid = 5, High = 10 }
impl FromStr for Level { type Err = String; fn from_str(s: &str) -> Result<Self, Self::Err> { Ok(match s.to_ascii_lowercase().as_str() { "low" => Level::Low, "mid" | "medium" => Level::Mid, "high" => Level::High, o => return Err(format!("no level {o}")) }) } }
impl TryFrom<i32> for Level { type Error = (); fn try_from(n: i32) -> Result<Self, ()> { [Level::Low, Level::Mid, Level::High].into_iter().find(|l| *l as i32 == n).ok_or(()) } }
fn dijkstra(g: &HashMap<u32, Vec<(u32, u64)>>, from: u32) -> BTreeMap<u32, (u64, Option<u32>)> {
    let mut dist = BTreeMap::new();
    let mut heap = BinaryHeap::from([Reverse((0u64, from, None))]);
    while let Some(Reverse((d, u, p))) = heap.pop() {
        if dist.contains_key(&u) { continue }
        dist.insert(u, (d, p));
        for &(v, w) in g.get(&u).into_iter().flatten() { if !dist.contains_key(&v) { heap.push(Reverse((d + w, v, Some(u)))) } }
    }
    dist
}
fn main() {
    let env = Env::default();
    for s in ["1 + 2 * 3", "-(2 ^ 3 ^ 0.5)", "max(1, x, 3) % 2", "sum(1,2,3)/4", "sqrt(2) $ 3", "foo(1)", "1.2.3", "(1", "pi*2"] {
        match eval(s, &env) { Ok(v) => println!("{s:<20} = {v:>10.4}"), Err(e) => println!("{s:<20} ! {e} / {}", e.source().map_or("-".to_string(), |s| s.to_string())) }
    }
    let l: Result<Vec<Level>, _> = "low,HIGH,medium".split(',').map(str::parse::<Level>).collect();
    println!("{l:?} {:?} {:?}", "x".parse::<Level>(), Level::try_from(5));
    let mut g: HashMap<u32, Vec<(u32, u64)>> = HashMap::new();
    for (a, b, w) in [(1, 2, 7), (1, 3, 2), (3, 2, 3), (2, 4, 1), (3, 4, 8)] { g.entry(a).or_default().push((b, w)); g.entry(b).or_default().push((a, w)); }
    println!("{:#?}", dijkstra(&g, 1));
    let words: BTreeSet<&str> = "the quick brown fox jumps over the lazy dog the end".split_whitespace().collect();
    let mut by_len: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    words.iter().for_each(|w| by_len.entry(w.len()).or_default().push(w));
    for (k, v) in by_len.iter().rev() { println!("{k}: {}", v.join("|")); }
}
