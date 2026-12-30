//! An expression evaluator with variables, functions and errors via `?` and `Box<dyn Error>`.
use std::collections::HashMap;
use std::error::Error;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
enum Token { Num(f64), Ident(String), Op(char), LParen, RParen, Comma }

#[derive(Debug, Clone)]
enum Expr {
    Num(f64),
    Var(String),
    Neg(Box<Expr>),
    Bin { op: char, left: Box<Expr>, right: Box<Expr> },
    Call { name: String, args: Vec<Expr> },
}

#[derive(Debug)]
enum EvalError { Unknown(String), DivideByZero, Arity { name: String, want: usize, got: usize } }
impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(n) => write!(f, "unknown name '{n}'"),
            Self::DivideByZero => f.write_str("division by zero"),
            Self::Arity { name, want, got } => write!(f, "{name} takes {want} argument{}, got {got}", if *want == 1 { "" } else { "s" }),
        }
    }
}
impl Error for EvalError {}

fn tokenize(src: &str) -> Result<Vec<Token>, Box<dyn Error>> {
    let mut tokens = Vec::new();
    let mut it = src.char_indices().peekable();
    while let Some(&(start, c)) = it.peek() {
        match c {
            ' ' | '\t' => { it.next(); }
            '0'..='9' | '.' => {
                let mut end = start;
                while let Some(&(i, c)) = it.peek() {
                    if !(c.is_ascii_digit() || c == '.') { break }
                    end = i + c.len_utf8();
                    it.next();
                }
                tokens.push(Token::Num(src[start..end].parse()?));
            }
            c if c.is_alphabetic() || c == '_' => {
                let word: String = std::iter::from_fn(|| it.next_if(|(_, c)| c.is_alphanumeric() || *c == '_').map(|(_, c)| c)).collect();
                tokens.push(Token::Ident(word));
            }
            '+' | '-' | '*' | '/' | '^' | '=' => { tokens.push(Token::Op(c)); it.next(); }
            '(' => { tokens.push(Token::LParen); it.next(); }
            ')' => { tokens.push(Token::RParen); it.next(); }
            ',' => { tokens.push(Token::Comma); it.next(); }
            _ => return Err(format!("unexpected {c:?} at {start}").into()),
        }
    }
    Ok(tokens)
}

struct Parser { tokens: Vec<Token>, pos: usize }
impl Parser {
    fn peek(&self) -> Option<&Token> { self.tokens.get(self.pos) }
    fn next(&mut self) -> Option<Token> { let t = self.tokens.get(self.pos).cloned(); self.pos += 1; t }
    fn expect(&mut self, t: Token) -> Result<(), Box<dyn Error>> {
        match self.next() { Some(x) if x == t => Ok(()), Some(x) => Err(format!("expected {t:?}, found {x:?}"))?, None => Err("unexpected end")? }
    }
    fn power(op: char) -> Option<(u8, u8)> {
        Some(match op { '+' | '-' => (1, 2), '*' | '/' => (3, 4), '^' => (8, 7), _ => return None })
    }
    fn expr(&mut self, min: u8) -> Result<Expr, Box<dyn Error>> {
        let mut left = match self.next().ok_or("unexpected end")? {
            Token::Num(n) => Expr::Num(n),
            Token::Op('-') => Expr::Neg(Box::new(self.expr(5)?)),
            Token::LParen => { let e = self.expr(0)?; self.expect(Token::RParen)?; e }
            Token::Ident(name) if self.peek() == Some(&Token::LParen) => {
                self.next();
                let mut args = vec![];
                if self.peek() != Some(&Token::RParen) {
                    loop {
                        args.push(self.expr(0)?);
                        if self.peek() == Some(&Token::Comma) { self.next(); } else { break }
                    }
                }
                self.expect(Token::RParen)?;
                Expr::Call { name, args }
            }
            Token::Ident(name) => Expr::Var(name),
            t => return Err(format!("unexpected {t:?}").into()),
        };
        while let Some(&Token::Op(op)) = self.peek() {
            let Some((l, r)) = Self::power(op) else { break };
            if l < min { break }
            self.next();
            left = Expr::Bin { op, left: Box::new(left), right: Box::new(self.expr(r)?) };
        }
        Ok(left)
    }
}

type Func = Box<dyn Fn(&[f64]) -> f64>;
struct Env { vars: HashMap<String, f64>, funcs: HashMap<&'static str, (usize, Func)> }
impl Env {
    fn new() -> Self {
        let mut funcs: HashMap<&'static str, (usize, Func)> = HashMap::new();
        funcs.insert("sqrt", (1, Box::new(|a| a[0].sqrt())));
        funcs.insert("max", (2, Box::new(|a| a[0].max(a[1]))));
        funcs.insert("hyp", (2, Box::new(|a| a.iter().map(|x| x * x).sum::<f64>().sqrt())));
        Env { vars: HashMap::from([("pi".to_string(), std::f64::consts::PI)]), funcs }
    }
    fn eval(&self, e: &Expr) -> Result<f64, EvalError> {
        Ok(match e {
            Expr::Num(n) => *n,
            Expr::Var(v) => *self.vars.get(v).ok_or_else(|| EvalError::Unknown(v.clone()))?,
            Expr::Neg(e) => -self.eval(e)?,
            Expr::Bin { op, left, right } => {
                let (l, r) = (self.eval(left)?, self.eval(right)?);
                match op { '+' => l + r, '-' => l - r, '*' => l * r, '/' if r == 0.0 => return Err(EvalError::DivideByZero), '/' => l / r, '^' => l.powf(r), _ => unreachable!("{op}") }
            }
            Expr::Call { name, args } => {
                let (want, f) = self.funcs.get(name.as_str()).ok_or_else(|| EvalError::Unknown(name.to_owned()))?;
                if *want != args.len() { return Err(EvalError::Arity { name: name.clone(), want: *want, got: args.len() }) }
                f(&args.iter().map(|a| self.eval(a)).collect::<Result<Vec<_>, _>>()?)
            }
        })
    }
    fn run(&mut self, line: &str) -> Result<f64, Box<dyn Error>> {
        let tokens = tokenize(line)?;
        let (target, tokens) = match &tokens[..] {
            [Token::Ident(name), Token::Op('='), rest @ ..] => (Some(name.clone()), rest.to_vec()),
            _ => (None, tokens),
        };
        let mut p = Parser { tokens, pos: 0 };
        let e = p.expr(0)?;
        if let Some(t) = p.peek() { return Err(format!("left over: {t:?}").into()) }
        let v = self.eval(&e)?;
        if let Some(name) = target { self.vars.insert(name, v); }
        Ok(v)
    }
}

fn main() {
    let mut env = Env::new();
    for line in ["1 + 2 * 3", "-2 ^ 2", "2 ^ 3 ^ 2", "(1 + 2) * -3", "r = 2.5", "area = pi * r ^ 2", "area / 0", "sqrt(hyp(3, 4) * 5)", "max(1)", "nope + 1", "1.2.3", "2 $ 3", "(1", "1 2", "max(r, 3) - 0.5", ""] {
        match env.run(line) {
            Ok(v) => println!("{line:<22} = {v:.4}"),
            Err(e) if e.is::<EvalError>() => println!("{line:<22} ! eval: {e}"),
            Err(e) => println!("{line:<22} ! {e}"),
        }
    }
}
