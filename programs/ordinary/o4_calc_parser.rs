// A calculator: tokens, a parser by precedence, variables and functions, with errors that show the place.
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Name(String),
    Op(char),
    Open,
    Close,
    Comma,
    Assign,
}

#[derive(Debug, Clone, PartialEq)]
struct Spanned<T> {
    value: T,
    at: usize,
}

#[derive(Debug, PartialEq)]
enum CalcError {
    Lex { at: usize, found: char },
    Parse { at: usize, expected: &'static str },
    UnknownName { at: usize, name: String },
    Arity { at: usize, name: String, wants: usize, got: usize },
    Math { at: usize, what: &'static str },
}

impl CalcError {
    fn at(&self) -> usize {
        match self {
            CalcError::Lex { at, .. } | CalcError::Parse { at, .. } | CalcError::UnknownName { at, .. } | CalcError::Arity { at, .. } | CalcError::Math { at, .. } => *at,
        }
    }
}

impl fmt::Display for CalcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CalcError::Lex { found, .. } => write!(f, "unexpected character {found:?}"),
            CalcError::Parse { expected, .. } => write!(f, "expected {expected}"),
            CalcError::UnknownName { name, .. } => write!(f, "`{name}` is not defined"),
            CalcError::Arity { name, wants, got, .. } => write!(f, "`{name}` takes {wants} argument{}, got {got}", if *wants == 1 { "" } else { "s" }),
            CalcError::Math { what, .. } => f.write_str(what),
        }
    }
}

fn tokens(text: &str) -> Result<Vec<Spanned<Token>>, CalcError> {
    let mut out = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some(&(at, c)) = chars.peek() {
        let token = match c {
            ' ' | '\t' => {
                chars.next();
                continue;
            }
            '0'..='9' | '.' => {
                let mut end = at;
                while let Some(&(i, d)) = chars.peek() {
                    if d.is_ascii_digit() || d == '.' || d == '_' {
                        end = i + d.len_utf8();
                        chars.next();
                    } else {
                        break;
                    }
                }
                let number = text[at..end].replace('_', "").parse().map_err(|_| CalcError::Parse { at, expected: "a number" })?;
                out.push(Spanned { value: Token::Number(number), at });
                continue;
            }
            c if c.is_alphabetic() => {
                let name: String = std::iter::from_fn(|| chars.next_if(|(_, c)| c.is_alphanumeric() || *c == '_').map(|(_, c)| c)).collect();
                out.push(Spanned { value: Token::Name(name), at });
                continue;
            }
            '+' | '-' | '*' | '/' | '^' | '%' => Token::Op(c),
            '(' => Token::Open,
            ')' => Token::Close,
            ',' => Token::Comma,
            '=' => Token::Assign,
            found => return Err(CalcError::Lex { at, found }),
        };
        chars.next();
        out.push(Spanned { value: token, at });
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq)]
enum Expr {
    Number(f64),
    Var(String, usize),
    Negate(Box<Expr>),
    Binary(Box<Expr>, char, Box<Expr>, usize),
    Call(String, Vec<Expr>, usize),
}

struct Parser<'t> {
    tokens: &'t [Spanned<Token>],
    pos: usize,
    end: usize,
}

impl<'t> Parser<'t> {
    fn peek(&self) -> Option<&'t Token> {
        self.tokens.get(self.pos).map(|t| &t.value)
    }
    fn here(&self) -> usize {
        self.tokens.get(self.pos).map_or(self.end, |t| t.at)
    }
    fn fail<T>(&self, expected: &'static str) -> Result<T, CalcError> {
        Err(CalcError::Parse { at: self.here(), expected })
    }
    fn binding(op: char) -> (u8, bool) {
        match op {
            '+' | '-' => (1, false),
            '*' | '/' | '%' => (2, false),
            _ => (4, true),
        }
    }
    fn expr(&mut self, min: u8) -> Result<Expr, CalcError> {
        let mut left = self.unary()?;
        while let Some(Token::Op(op)) = self.peek() {
            let (power, right_assoc) = Self::binding(*op);
            if power < min {
                break;
            }
            let at = self.here();
            self.pos += 1;
            let right = self.expr(if right_assoc { power } else { power + 1 })?;
            left = Expr::Binary(Box::new(left), *op, Box::new(right), at);
        }
        Ok(left)
    }
    fn unary(&mut self) -> Result<Expr, CalcError> {
        if let Some(Token::Op('-')) = self.peek() {
            self.pos += 1;
            return Ok(Expr::Negate(Box::new(self.expr(3)?)));
        }
        self.atom()
    }
    fn atom(&mut self) -> Result<Expr, CalcError> {
        let at = self.here();
        let Some(token) = self.peek() else { return self.fail("a value") };
        self.pos += 1;
        match token {
            Token::Number(n) => Ok(Expr::Number(*n)),
            Token::Open => {
                let inner = self.expr(0)?;
                self.close()?;
                Ok(inner)
            }
            Token::Name(name) if self.peek() == Some(&Token::Open) => {
                self.pos += 1;
                let mut args = Vec::new();
                if self.peek() != Some(&Token::Close) {
                    loop {
                        args.push(self.expr(0)?);
                        if self.peek() == Some(&Token::Comma) { self.pos += 1 } else { break }
                    }
                }
                self.close()?;
                Ok(Expr::Call(name.clone(), args, at))
            }
            Token::Name(name) => Ok(Expr::Var(name.clone(), at)),
            _ => {
                self.pos -= 1;
                self.fail("a value")
            }
        }
    }
    fn close(&mut self) -> Result<(), CalcError> {
        if self.peek() == Some(&Token::Close) {
            self.pos += 1;
            Ok(())
        } else {
            self.fail("`)`")
        }
    }
}

type Function = (usize, fn(&[f64]) -> f64);

struct Session {
    vars: HashMap<String, f64>,
    functions: HashMap<&'static str, Function>,
}

impl Session {
    fn new() -> Self {
        let mut functions: HashMap<&'static str, Function> = HashMap::new();
        functions.insert("sqrt", (1, |a| a[0].sqrt()));
        functions.insert("abs", (1, |a| a[0].abs()));
        functions.insert("min", (2, |a| a[0].min(a[1])));
        functions.insert("max", (2, |a| a[0].max(a[1])));
        functions.insert("hypot", (2, |a| (a[0] * a[0] + a[1] * a[1]).sqrt()));
        functions.insert("round", (2, |a| {
            let scale = 10f64.powi(a[1] as i32);
            (a[0] * scale).round() / scale
        }));
        let vars = HashMap::from([("pi".to_string(), std::f64::consts::PI), ("e".to_string(), std::f64::consts::E)]);
        Session { vars, functions }
    }

    fn eval(&self, expr: &Expr) -> Result<f64, CalcError> {
        Ok(match expr {
            Expr::Number(n) => *n,
            Expr::Var(name, at) => *self.vars.get(name).ok_or_else(|| CalcError::UnknownName { at: *at, name: name.clone() })?,
            Expr::Negate(inner) => -self.eval(inner)?,
            Expr::Binary(l, op, r, at) => {
                let (a, b) = (self.eval(l)?, self.eval(r)?);
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '/' | '%' if b == 0.0 => return Err(CalcError::Math { at: *at, what: "division by zero" }),
                    '/' => a / b,
                    '%' => a % b,
                    _ => {
                        let p = a.powf(b);
                        if p.is_nan() {
                            return Err(CalcError::Math { at: *at, what: "this power has no real value" });
                        }
                        p
                    }
                }
            }
            Expr::Call(name, args, at) => {
                let (wants, f) = self.functions.get(name.as_str()).ok_or_else(|| CalcError::UnknownName { at: *at, name: name.clone() })?;
                if *wants != args.len() {
                    return Err(CalcError::Arity { at: *at, name: name.clone(), wants: *wants, got: args.len() });
                }
                let values = args.iter().map(|a| self.eval(a)).collect::<Result<Vec<_>, _>>()?;
                let result = f(&values);
                if result.is_nan() {
                    return Err(CalcError::Math { at: *at, what: "the result is not a number" });
                }
                result
            }
        })
    }

    fn run(&mut self, line: &str) -> Result<Option<(Option<String>, f64)>, CalcError> {
        let tokens = tokens(line)?;
        if tokens.is_empty() {
            return Ok(None);
        }
        let (target, rest) = match &tokens[..] {
            [Spanned { value: Token::Name(name), .. }, Spanned { value: Token::Assign, .. }, rest @ ..] => (Some(name.clone()), rest),
            all => (None, all),
        };
        let mut parser = Parser { tokens: rest, pos: 0, end: line.len() };
        let expr = parser.expr(0)?;
        if parser.pos < rest.len() {
            return parser.fail("an operator or the end");
        }
        let value = self.eval(&expr)?;
        if let Some(name) = &target {
            self.vars.insert(name.clone(), value);
        }
        self.vars.insert("ans".to_string(), value);
        Ok(Some((target, value)))
    }
}

fn main() {
    let lines = [
        "1 + 2 * 3", "(1 + 2) * 3", "2 ^ 3 ^ 2", "-2 ^ 2", "10 / 4 % 2", "r = 2.5", "area = pi * r ^ 2", "round(area, 3)",
        "hypot(3, 4) + sqrt(ans)", "max(min(7, 1_000), abs(-9))", "", "1 / (r - 2.5)", "2 * (3 + 4", "3 $ 4", "sqrt(1, 2)",
        "unknown + 1", "nothing(1)", "sqrt(0 - 1)", "1 2", "x = ", "(0 - 8) ^ 0.5", "7 * ans", "1.2.3 + 1", "é = 2", "é * é",
    ];
    let mut session = Session::new();
    for line in lines {
        match session.run(line) {
            Ok(None) => println!("(nothing)"),
            Ok(Some((Some(name), value))) => println!("{line:<28} {name} = {value}"),
            Ok(Some((None, value))) => println!("{line:<28} = {value}"),
            Err(e) => {
                println!("{line}");
                println!("{}^ {e}", " ".repeat(line[..e.at()].chars().count()));
            }
        }
    }
    let mut names: Vec<(&String, &f64)> = session.vars.iter().collect();
    names.sort_by(|a, b| a.0.cmp(b.0));
    for (name, value) in names {
        println!("{name:>5} = {value:.4}");
    }
}
