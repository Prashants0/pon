//! A tree-walking interpreter for a small dynamic language with closures.
//! Environments are reference counted; functions capture their defining scope.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::{self, Display, Write};
use std::iter::Peekable;
use std::rc::Rc;
use std::str::Chars;

// ----- tokens ---------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Name(String),
    Kw(&'static str),
    Op(&'static str),
    End,
}

const KEYWORDS: &[&str] = &[
    "let", "fn", "if", "else", "while", "for", "in", "return", "true", "false", "nil", "and", "or", "break",
    "continue",
];

const OPERATORS: &[&str] = &[
    "==", "!=", "<=", ">=", "..", "->", "+", "-", "*", "/", "%", "<", ">", "=", "!", "(", ")", "{", "}", "[",
    "]", ",", ";", ".", ":",
];

#[derive(Clone, Debug)]
struct Spanned {
    tok: Tok,
    line: u32,
}

struct Lexer<'s> {
    chars: Peekable<Chars<'s>>,
    line: u32,
    /// the first dot of a range was read together with a number
    dots: bool,
}

impl<'s> Lexer<'s> {
    fn new(src: &'s str) -> Self {
        Self { chars: src.chars().peekable(), line: 1, dots: false }
    }

    fn take_while<F: Fn(char) -> bool>(&mut self, pred: F) -> String {
        let mut s = String::new();
        while let Some(c) = self.chars.next_if(|c| pred(*c)) {
            s.push(c);
        }
        s
    }

    fn skip_blank(&mut self) {
        while let Some(&c) = self.chars.peek() {
            match c {
                '\n' => {
                    self.line += 1;
                    self.chars.next();
                }
                '#' => {
                    self.take_while(|c| c != '\n');
                }
                c if c.is_whitespace() => {
                    self.chars.next();
                }
                _ => break,
            }
        }
    }

    fn string(&mut self) -> Result<Tok, Error> {
        let line = self.line;
        let mut out = String::new();
        loop {
            match self.chars.next() {
                Some('"') => return Ok(Tok::Str(out)),
                Some('\\') => match self.chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(c @ ('"' | '\\')) => out.push(c),
                    other => return Err(Error::syntax(line, format!("bad escape {other:?}"))),
                },
                Some(c) => out.push(c),
                None => return Err(Error::syntax(line, "unterminated string")),
            }
        }
    }

    fn token(&mut self) -> Result<Spanned, Error> {
        if self.dots {
            self.dots = false;
            self.chars.next();
            return Ok(Spanned { tok: Tok::Op(".."), line: self.line });
        }
        self.skip_blank();
        let line = self.line;
        let Some(&c) = self.chars.peek() else {
            return Ok(Spanned { tok: Tok::End, line });
        };
        let tok = match c {
            '0'..='9' => {
                let mut text = self.take_while(|c| c.is_ascii_digit());
                // `1..3` is a range, `1.5` a number
                if self.chars.next_if(|c| *c == '.').is_some() {
                    if self.chars.peek().is_some_and(|c| c.is_ascii_digit()) {
                        text.push('.');
                        text.push_str(&self.take_while(|c| c.is_ascii_digit()));
                    } else {
                        self.dots = true;
                    }
                }
                Tok::Num(text.parse().map_err(|_| Error::syntax(line, "bad number"))?)
            }
            'a'..='z' | 'A'..='Z' | '_' => {
                let word = self.take_while(|c| c.is_alphanumeric() || c == '_');
                match KEYWORDS.iter().find(|k| **k == word) {
                    Some(k) => Tok::Kw(k),
                    None => Tok::Name(word),
                }
            }
            '"' => {
                self.chars.next();
                self.string()?
            }
            _ => {
                self.chars.next();
                let next = self.chars.peek().copied();
                let two = next.map(|n| [c, n].iter().collect::<String>());
                if let Some(op) = OPERATORS.iter().find(|o| Some(**o) == two.as_deref()) {
                    self.chars.next();
                    Tok::Op(op)
                } else if let Some(op) = OPERATORS.iter().find(|o| o.len() == 1 && o.starts_with(c)) {
                    Tok::Op(op)
                } else {
                    return Err(Error::syntax(line, format!("unexpected '{c}'")));
                }
            }
        };
        Ok(Spanned { tok, line })
    }
}

impl Iterator for Lexer<'_> {
    type Item = Result<Spanned, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        match self.token() {
            Ok(Spanned { tok: Tok::End, .. }) => None,
            other => Some(other),
        }
    }
}

// ----- errors ---------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum ErrorKind {
    Syntax,
    Name,
    Type,
    Index,
    Limit,
    User,
}

#[derive(Debug, Clone, PartialEq)]
struct Error {
    kind: ErrorKind,
    line: u32,
    message: String,
    trace: Vec<String>,
}

impl Error {
    fn new(kind: ErrorKind, line: u32, message: impl Into<String>) -> Self {
        Error { kind, line, message: message.into(), trace: Vec::new() }
    }

    fn syntax(line: u32, message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Syntax, line, message)
    }
}

impl Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:?} error on line {}: {}", self.kind, self.line, self.message)?;
        for t in &self.trace {
            write!(f, "\n  in {t}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}

// ----- syntax tree ----------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug)]
struct Node {
    line: u32,
    kind: Kind,
}

#[derive(Debug)]
enum Kind {
    Nil,
    Bool(bool),
    Num(f64),
    Str(String),
    Var(String),
    List(Vec<Node>),
    Map(Vec<(String, Node)>),
    Binary(Op, Box<Node>, Box<Node>),
    And(Box<Node>, Box<Node>),
    Or(Box<Node>, Box<Node>),
    Neg(Box<Node>),
    Not(Box<Node>),
    Call(Box<Node>, Vec<Node>),
    Index(Box<Node>, Box<Node>),
    Field(Box<Node>, String),
    Range(Box<Node>, Box<Node>),
    Func(Rc<FuncDef>),
    Assign(Box<Node>, Box<Node>),
    Let(String, Box<Node>),
    If(Box<Node>, Box<Node>, Option<Box<Node>>),
    While(Box<Node>, Box<Node>),
    For(String, Box<Node>, Box<Node>),
    Block(Vec<Node>),
    Return(Option<Box<Node>>),
    Break,
    Continue,
}

#[derive(Debug)]
struct FuncDef {
    name: String,
    params: Vec<String>,
    body: Node,
}

struct Parser {
    toks: Vec<Spanned>,
    at: usize,
    lambdas: usize,
}

type PResult = Result<Node, Error>;

impl Parser {
    fn parse(src: &str) -> Result<Vec<Node>, Error> {
        let toks = Lexer::new(src).collect::<Result<Vec<_>, _>>()?;
        let mut p = Parser { toks, at: 0, lambdas: 0 };
        let mut out = vec![];
        while p.at < p.toks.len() {
            out.push(p.statement()?);
        }
        Ok(out)
    }

    fn peek(&self) -> &Tok {
        self.toks.get(self.at).map_or(&Tok::End, |s| &s.tok)
    }

    fn line(&self) -> u32 {
        self.toks.get(self.at).or(self.toks.last()).map(|s| s.line).unwrap_or(1)
    }

    fn accept(&mut self, op: &str) -> bool {
        let yes = match self.peek() {
            Tok::Op(o) | Tok::Kw(o) => *o == op,
            _ => false,
        };
        self.at += yes as usize;
        yes
    }

    fn expect(&mut self, op: &str) -> Result<(), Error> {
        if self.accept(op) {
            return Ok(());
        }
        Err(Error::syntax(self.line(), format!("expected '{op}', found {:?}", self.peek())))
    }

    fn name(&mut self) -> Result<String, Error> {
        let Tok::Name(n) = self.peek().clone() else {
            return Err(Error::syntax(self.line(), format!("expected a name, found {:?}", self.peek())));
        };
        self.at += 1;
        Ok(n)
    }

    fn node(&self, line: u32, kind: Kind) -> Node {
        Node { line, kind }
    }

    fn block(&mut self) -> PResult {
        let line = self.line();
        self.expect("{")?;
        let mut body = Vec::new();
        while !self.accept("}") {
            if self.at >= self.toks.len() {
                return Err(Error::syntax(line, "block is never closed"));
            }
            body.push(self.statement()?);
        }
        Ok(self.node(line, Kind::Block(body)))
    }

    fn statement(&mut self) -> PResult {
        let line = self.line();
        let node = if self.accept("let") {
            let name = self.name()?;
            self.expect("=")?;
            let value = self.expression()?;
            self.expect(";")?;
            Kind::Let(name, Box::new(value))
        } else if self.accept("if") {
            return self.if_tail(line);
        } else if self.accept("while") {
            let cond = self.expression()?;
            Kind::While(Box::new(cond), Box::new(self.block()?))
        } else if self.accept("for") {
            let var = self.name()?;
            self.expect("in")?;
            let iter = self.expression()?;
            Kind::For(var, Box::new(iter), Box::new(self.block()?))
        } else if self.accept("return") {
            let value = if *self.peek() == Tok::Op(";") { None } else { Some(Box::new(self.expression()?)) };
            self.expect(";")?;
            Kind::Return(value)
        } else if self.accept("break") {
            self.expect(";")?;
            Kind::Break
        } else if self.accept("continue") {
            self.expect(";")?;
            Kind::Continue
        } else if self.peek() == &Tok::Kw("fn") && matches!(self.toks.get(self.at + 1), Some(Spanned { tok: Tok::Name(_), .. })) {
            self.at += 1;
            let name = self.name()?;
            let func = self.function(name.clone())?;
            Kind::Let(name, Box::new(func))
        } else if *self.peek() == Tok::Op("{") {
            return self.block();
        } else {
            let target = self.expression()?;
            let kind = if self.accept("=") {
                if !matches!(target.kind, Kind::Var(_) | Kind::Index(..) | Kind::Field(..)) {
                    return Err(Error::syntax(line, "cannot assign to this expression"));
                }
                Kind::Assign(Box::new(target), Box::new(self.expression()?))
            } else {
                target.kind
            };
            self.expect(";")?;
            kind
        };
        Ok(self.node(line, node))
    }

    fn if_tail(&mut self, line: u32) -> PResult {
        let cond = self.expression()?;
        let then = self.block()?;
        let other = if self.accept("else") {
            let l = self.line();
            Some(Box::new(if self.accept("if") { self.if_tail(l)? } else { self.block()? }))
        } else {
            None
        };
        Ok(self.node(line, Kind::If(Box::new(cond), Box::new(then), other)))
    }

    fn function(&mut self, name: String) -> PResult {
        let line = self.line();
        self.expect("(")?;
        let mut params = Vec::new();
        while !self.accept(")") {
            if !params.is_empty() {
                self.expect(",")?;
            }
            params.push(self.name()?);
        }
        let body = if self.accept("->") {
            let l = self.line();
            let e = self.expression()?;
            self.node(l, Kind::Return(Some(Box::new(e))))
        } else {
            self.block()?
        };
        Ok(self.node(line, Kind::Func(Rc::new(FuncDef { name, params, body }))))
    }

    fn expression(&mut self) -> PResult {
        self.or()
    }

    fn or(&mut self) -> PResult {
        let mut left = self.and()?;
        while self.accept("or") {
            let line = left.line;
            left = Node { line, kind: Kind::Or(Box::new(left), Box::new(self.and()?)) };
        }
        Ok(left)
    }

    fn and(&mut self) -> PResult {
        let mut left = self.binary(0)?;
        while self.accept("and") {
            let line = left.line;
            left = Node { line, kind: Kind::And(Box::new(left), Box::new(self.binary(0)?)) };
        }
        Ok(left)
    }

    fn binary(&mut self, min: u8) -> PResult {
        let mut left = self.unary()?;
        loop {
            let (prec, op) = match self.peek() {
                Tok::Op("==") => (1, Some(Op::Eq)),
                Tok::Op("!=") => (1, Some(Op::Ne)),
                Tok::Op("<") => (2, Some(Op::Lt)),
                Tok::Op("<=") => (2, Some(Op::Le)),
                Tok::Op(">") => (2, Some(Op::Gt)),
                Tok::Op(">=") => (2, Some(Op::Ge)),
                Tok::Op("..") => (3, None),
                Tok::Op("+") => (4, Some(Op::Add)),
                Tok::Op("-") => (4, Some(Op::Sub)),
                Tok::Op("*") => (5, Some(Op::Mul)),
                Tok::Op("/") => (5, Some(Op::Div)),
                Tok::Op("%") => (5, Some(Op::Mod)),
                _ => break,
            };
            if prec <= min {
                break;
            }
            let line = self.line();
            self.at += 1;
            let right = Box::new(self.binary(prec)?);
            let left_box = Box::new(left);
            left = self.node(
                line,
                match op {
                    Some(op) => Kind::Binary(op, left_box, right),
                    None => Kind::Range(left_box, right),
                },
            );
        }
        Ok(left)
    }

    fn unary(&mut self) -> PResult {
        let line = self.line();
        if self.accept("-") {
            let e = self.unary()?;
            return Ok(self.node(line, Kind::Neg(Box::new(e))));
        }
        if self.accept("!") {
            let e = self.unary()?;
            return Ok(self.node(line, Kind::Not(Box::new(e))));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> PResult {
        let mut e = self.atom()?;
        loop {
            let line = self.line();
            if self.accept("(") {
                let args = self.sequence(")")?;
                e = self.node(line, Kind::Call(Box::new(e), args));
            } else if self.accept("[") {
                let i = self.expression()?;
                self.expect("]")?;
                e = self.node(line, Kind::Index(Box::new(e), Box::new(i)));
            } else if self.accept(".") {
                let n = self.name()?;
                e = self.node(line, Kind::Field(Box::new(e), n));
            } else {
                return Ok(e);
            }
        }
    }

    fn sequence(&mut self, close: &str) -> Result<Vec<Node>, Error> {
        let mut items = Vec::new();
        while !self.accept(close) {
            if !items.is_empty() {
                self.expect(",")?;
                if self.accept(close) {
                    break;
                }
            }
            items.push(self.expression()?);
        }
        Ok(items)
    }

    fn atom(&mut self) -> PResult {
        let line = self.line();
        let tok = self.peek().clone();
        self.at += 1;
        let kind = match tok {
            Tok::Num(n) => Kind::Num(n),
            Tok::Str(s) => Kind::Str(s),
            Tok::Name(n) => Kind::Var(n),
            Tok::Kw("true") => Kind::Bool(true),
            Tok::Kw("false") => Kind::Bool(false),
            Tok::Kw("nil") => Kind::Nil,
            Tok::Kw("fn") => {
                self.lambdas += 1;
                let name = format!("lambda#{}", self.lambdas);
                return self.function(name);
            }
            Tok::Op("(") => {
                let e = self.expression()?;
                self.expect(")")?;
                return Ok(e);
            }
            Tok::Op("[") => Kind::List(self.sequence("]")?),
            Tok::Op("{") => {
                let mut pairs = Vec::new();
                while !self.accept("}") {
                    if !pairs.is_empty() {
                        self.expect(",")?;
                    }
                    let key = self.name()?;
                    self.expect(":")?;
                    pairs.push((key, self.expression()?));
                }
                Kind::Map(pairs)
            }
            other => return Err(Error::syntax(line, format!("unexpected {other:?}"))),
        };
        Ok(self.node(line, kind))
    }
}

// ----- values ---------------------------------------------------------------

type NativeFn = fn(&mut Interp, Vec<Value>) -> Result<Value, String>;

#[derive(Clone)]
enum Value {
    Nil,
    Bool(bool),
    Num(f64),
    Str(String),
    List(Rc<RefCell<Vec<Value>>>),
    Map(Rc<RefCell<HashMap<String, Value>>>),
    Closure(Rc<Closure>),
    Native(&'static str, NativeFn),
}

struct Closure {
    def: Rc<FuncDef>,
    env: Env,
}

impl Value {
    fn list(items: Vec<Value>) -> Value {
        Value::List(Rc::new(RefCell::new(items)))
    }

    fn kind(&self) -> &'static str {
        match self {
            Value::Nil => "nil",
            Value::Bool(_) => "bool",
            Value::Num(_) => "number",
            Value::Str(_) => "string",
            Value::List(_) => "list",
            Value::Map(_) => "map",
            Value::Closure(_) | Value::Native(..) => "function",
        }
    }

    fn truthy(&self) -> bool {
        !matches!(self, Value::Nil | Value::Bool(false))
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Nil, Value::Nil) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Num(a), Value::Num(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::List(a), Value::List(b)) => Rc::ptr_eq(a, b) || *a.borrow() == *b.borrow(),
            (Value::Map(a), Value::Map(b)) => Rc::ptr_eq(a, b),
            (Value::Closure(a), Value::Closure(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Nil => f.write_str("nil"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Num(n) => write!(f, "{n}"),
            Value::Str(s) => write!(f, "{s}"),
            Value::List(items) => {
                f.write_char('[')?;
                for (i, v) in items.borrow().iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    match v {
                        Value::Str(s) => write!(f, "{s:?}")?,
                        v => write!(f, "{v}")?,
                    }
                }
                f.write_char(']')
            }
            Value::Map(m) => {
                let m = m.borrow();
                let mut keys: Vec<_> = m.keys().cloned().collect();
                keys.sort();
                let body: Vec<String> = keys.iter().map(|k| format!("{k}: {}", m[k])).collect();
                write!(f, "{{{}}}", body.join(", "))
            }
            Value::Closure(c) => write!(f, "<fn {}/{}>", c.def.name, c.def.params.len()),
            Value::Native(name, _) => write!(f, "<native {name}>"),
        }
    }
}

impl From<f64> for Value {
    fn from(n: f64) -> Self {
        Value::Num(n)
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Value::Bool(b)
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::Str(String::from(s))
    }
}

impl From<String> for Value {
    fn from(s: String) -> Self {
        Value::Str(s)
    }
}

#[derive(Clone)]
struct Env(Rc<Scope>);

struct Scope {
    vars: RefCell<Vec<(String, Value)>>,
    parent: Option<Env>,
}

impl Env {
    fn root() -> Env {
        Env(Rc::new(Scope { vars: RefCell::new(Vec::new()), parent: None }))
    }

    fn child(&self) -> Env {
        Env(Rc::new(Scope { vars: RefCell::default(), parent: Some(self.clone()) }))
    }

    fn define(&self, name: String, value: Value) {
        let mut vars = self.0.vars.borrow_mut();
        if let Some(slot) = vars.iter_mut().find(|(n, _)| *n == name) {
            slot.1 = value;
        } else {
            vars.push((name, value));
        }
    }

    fn get(&self, name: &str) -> Option<Value> {
        let mut env = Some(self);
        while let Some(e) = env {
            if let Some((_, v)) = e.0.vars.borrow().iter().find(|(n, _)| n == name) {
                return Some(v.clone());
            }
            env = e.0.parent.as_ref();
        }
        None
    }

    fn set(&self, name: &str, value: Value) -> bool {
        if let Some(slot) = self.0.vars.borrow_mut().iter_mut().find(|(n, _)| n == name) {
            slot.1 = value;
            return true;
        }
        match &self.0.parent {
            Some(p) => p.set(name, value),
            None => false,
        }
    }
}

// ----- interpreter ----------------------------------------------------------

enum Flow {
    Next(Value),
    Return(Value),
    Break,
    Continue,
}

struct Interp {
    globals: Env,
    output: String,
    depth: usize,
    calls: u64,
}

impl Interp {
    const MAX_DEPTH: usize = 80;

    fn new() -> Self {
        let globals = Env::root();
        for (name, f) in natives() {
            globals.define(String::from(name), Value::Native(name, f));
        }
        Interp { globals, output: String::new(), depth: 0, calls: 0 }
    }

    fn run(&mut self, src: &str) -> Result<Value, Error> {
        let program = Parser::parse(src)?;
        let env = self.globals.clone();
        let mut last = Value::Nil;
        for node in &program {
            match self.exec(node, &env)? {
                Flow::Next(v) => last = v,
                Flow::Return(v) => return Ok(v),
                Flow::Break | Flow::Continue => {
                    return Err(Error::syntax(node.line, "break outside of a loop"));
                }
            }
        }
        Ok(last)
    }

    fn exec(&mut self, node: &Node, env: &Env) -> Result<Flow, Error> {
        match &node.kind {
            Kind::Let(name, value) => {
                let v = self.eval(value, env)?;
                env.define(name.clone(), v);
            }
            Kind::If(cond, then, other) => {
                if self.eval(cond, env)?.truthy() {
                    return self.exec(then, env);
                } else if let Some(other) = other {
                    return self.exec(other, env);
                }
            }
            Kind::While(cond, body) => {
                while self.eval(cond, env)?.truthy() {
                    match self.exec(body, env)? {
                        Flow::Break => break,
                        ret @ Flow::Return(_) => return Ok(ret),
                        Flow::Next(_) | Flow::Continue => {}
                    }
                }
            }
            Kind::For(var, iter, body) => {
                let items: Box<dyn Iterator<Item = Value>> = match &iter.kind {
                    Kind::Range(a, b) => {
                        let lo = self.number(a, env)? as i64;
                        let hi = self.number(b, env)? as i64;
                        Box::new((lo..hi).map(|i| Value::Num(i as f64)))
                    }
                    _ => match self.eval(iter, env)? {
                        Value::List(l) => {
                            let copy = l.borrow().clone();
                            Box::new(copy.into_iter())
                        }
                        Value::Map(m) => {
                            let mut keys: Vec<_> = m.borrow().keys().cloned().collect();
                            keys.sort_unstable();
                            Box::new(keys.into_iter().map(Value::Str))
                        }
                        v => return Err(Error::new(ErrorKind::Type, iter.line, format!("cannot loop over {}", v.kind()))),
                    },
                };
                for item in items {
                    let scope = env.child();
                    scope.define(var.clone(), item);
                    match self.exec(body, &scope)? {
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        _ => continue,
                    }
                }
            }
            Kind::Block(nodes) => {
                let scope = env.child();
                let mut last = Value::Nil;
                for n in nodes {
                    match self.exec(n, &scope)? {
                        Flow::Next(v) => last = v,
                        other => return Ok(other),
                    }
                }
                return Ok(Flow::Next(last));
            }
            Kind::Return(value) => {
                let v = match value {
                    Some(e) => self.eval(e, env)?,
                    None => Value::Nil,
                };
                return Ok(Flow::Return(v));
            }
            Kind::Break => return Ok(Flow::Break),
            Kind::Continue => return Ok(Flow::Continue),
            Kind::Assign(target, value) => {
                let v = self.eval(value, env)?;
                self.assign(target, v, env)?;
            }
            _ => return self.eval(node, env).map(Flow::Next),
        }
        Ok(Flow::Next(Value::Nil))
    }

    fn number(&mut self, node: &Node, env: &Env) -> Result<f64, Error> {
        match self.eval(node, env)? {
            Value::Num(n) => Ok(n),
            v => Err(Error::new(ErrorKind::Type, node.line, format!("expected a number, got {}", v.kind()))),
        }
    }

    fn assign(&mut self, target: &Node, value: Value, env: &Env) -> Result<(), Error> {
        let line = target.line;
        match &target.kind {
            Kind::Var(name) => {
                if !env.set(name, value) {
                    return Err(Error::new(ErrorKind::Name, line, format!("'{name}' is not defined")));
                }
            }
            Kind::Index(base, index) => {
                let base = self.eval(base, env)?;
                let index = self.eval(index, env)?;
                match (&base, &index) {
                    (Value::List(items), Value::Num(i)) => {
                        let mut items = items.borrow_mut();
                        let len = items.len();
                        match items.as_mut_slice().get_mut(*i as usize) {
                            Some(slot) if *i >= 0.0 => *slot = value,
                            _ => return Err(Error::new(ErrorKind::Index, line, format!("index {i} out of {len}"))),
                        }
                    }
                    (Value::Map(m), Value::Str(k)) => {
                        m.borrow_mut().insert(k.clone(), value);
                    }
                    _ => {
                        let msg = format!("cannot index {} with {}", base.kind(), index.kind());
                        return Err(Error::new(ErrorKind::Type, line, msg));
                    }
                }
            }
            Kind::Field(base, name) => match self.eval(base, env)? {
                Value::Map(m) => {
                    m.borrow_mut().insert(name.clone(), value);
                }
                v => return Err(Error::new(ErrorKind::Type, line, format!("{} has no fields", v.kind()))),
            },
            _ => unreachable!("checked by the parser"),
        }
        Ok(())
    }

    fn eval(&mut self, node: &Node, env: &Env) -> Result<Value, Error> {
        let line = node.line;
        Ok(match &node.kind {
            Kind::Nil => Value::Nil,
            Kind::Bool(b) => Value::Bool(*b),
            Kind::Num(n) => Value::Num(*n),
            Kind::Str(s) => Value::Str(s.clone()),
            Kind::Var(name) => env
                .get(name)
                .ok_or_else(|| Error::new(ErrorKind::Name, line, format!("'{name}' is not defined")))?,
            Kind::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for i in items {
                    out.push(self.eval(i, env)?);
                }
                Value::list(out)
            }
            Kind::Map(pairs) => {
                let mut m = HashMap::new();
                for (k, v) in pairs {
                    m.insert(k.clone(), self.eval(v, env)?);
                }
                Value::Map(Rc::new(RefCell::new(m)))
            }
            Kind::And(a, b) => {
                let left = self.eval(a, env)?;
                if left.truthy() { self.eval(b, env)? } else { left }
            }
            Kind::Or(a, b) => {
                let left = self.eval(a, env)?;
                if left.truthy() { left } else { self.eval(b, env)? }
            }
            Kind::Neg(e) => Value::Num(-self.number(e, env)?),
            Kind::Not(e) => Value::Bool(!self.eval(e, env)?.truthy()),
            Kind::Binary(op, a, b) => {
                let (l, r) = (self.eval(a, env)?, self.eval(b, env)?);
                binary(*op, &l, &r).map_err(|m| Error::new(ErrorKind::Type, line, m))?
            }
            Kind::Range(a, b) => {
                let (lo, hi) = (self.number(a, env)? as i64, self.number(b, env)? as i64);
                Value::list((lo..hi).map(|i| Value::from(i as f64)).collect())
            }
            Kind::Func(def) => Value::Closure(Rc::new(Closure { def: Rc::clone(def), env: env.clone() })),
            Kind::Call(callee, args) => {
                let f = self.eval(callee, env)?;
                let args = args.iter().map(|a| self.eval(a, env)).collect::<Result<Vec<_>, _>>()?;
                self.call(&f, args, line)?
            }
            Kind::Index(base, index) => {
                let (base, index) = (self.eval(base, env)?, self.eval(index, env)?);
                match (&base, &index) {
                    (Value::List(l), Value::Num(i)) => {
                        let l = l.borrow();
                        if *i < 0.0 {
                            l.len().checked_sub(-*i as usize).and_then(|i| l.as_slice().get(i)).cloned()
                        } else {
                            l.as_slice().get(*i as usize).cloned()
                        }
                        .ok_or_else(|| Error::new(ErrorKind::Index, line, format!("index {i} out of {}", l.len())))?
                    }
                    (Value::Map(m), Value::Str(k)) => m.borrow().get(k).cloned().unwrap_or(Value::Nil),
                    (Value::Str(s), Value::Num(i)) => match s.chars().nth(*i as usize) {
                        Some(c) => Value::from(c.to_string()),
                        None => Value::Nil,
                    },
                    _ => {
                        let msg = format!("cannot index {} with {}", base.kind(), index.kind());
                        return Err(Error::new(ErrorKind::Type, line, msg));
                    }
                }
            }
            Kind::Field(base, name) => match self.eval(base, env)? {
                Value::Map(m) => m.borrow().get(name).cloned().unwrap_or(Value::Nil),
                v => return Err(Error::new(ErrorKind::Type, line, format!("{} has no fields", v.kind()))),
            },
            Kind::Let(..)
            | Kind::Assign(..)
            | Kind::If(..)
            | Kind::While(..)
            | Kind::For(..)
            | Kind::Block(_)
            | Kind::Return(_)
            | Kind::Break
            | Kind::Continue => return Err(Error::syntax(line, "statement used as a value")),
        })
    }

    fn call(&mut self, f: &Value, args: Vec<Value>, line: u32) -> Result<Value, Error> {
        self.calls += 1;
        match f {
            Value::Native(name, func) => {
                func(self, args).map_err(|m| Error::new(ErrorKind::User, line, format!("{name}: {m}")))
            }
            Value::Closure(c) => {
                let def = &c.def;
                if def.params.len() != args.len() {
                    let msg = format!("{} takes {} arguments, got {}", def.name, def.params.len(), args.len());
                    return Err(Error::new(ErrorKind::Type, line, msg));
                }
                if self.depth == Self::MAX_DEPTH {
                    return Err(Error::new(ErrorKind::Limit, line, "stack overflow"));
                }
                let env = c.env.child();
                for (p, a) in def.params.iter().zip(args) {
                    env.define(p.clone(), a);
                }
                self.depth += 1;
                let result = self.exec(&def.body, &env);
                self.depth -= 1;
                match result {
                    Ok(Flow::Return(v)) => Ok(v),
                    Ok(Flow::Next(_)) => Ok(Value::Nil),
                    Ok(_) => Err(Error::syntax(line, "break outside of a loop")),
                    Err(mut e) => {
                        if e.trace.len() < 3 {
                            e.trace.push(format!("{} (called on line {line})", def.name));
                        }
                        Err(e)
                    }
                }
            }
            v => Err(Error::new(ErrorKind::Type, line, format!("{} is not callable", v.kind()))),
        }
    }
}

fn binary(op: Op, l: &Value, r: &Value) -> Result<Value, String> {
    match (op, l, r) {
        (Op::Eq, ..) => Ok(Value::Bool(l == r)),
        (Op::Ne, ..) => Ok(Value::Bool(l != r)),
        (_, Value::Num(a), Value::Num(b)) => Ok(match op {
            Op::Add => (a + b).into(),
            Op::Sub => (a - b).into(),
            Op::Mul => (a * b).into(),
            Op::Div => (a / b).into(),
            Op::Mod => a.rem_euclid(*b).into(),
            Op::Lt => (a < b).into(),
            Op::Le => (a <= b).into(),
            Op::Gt => (a > b).into(),
            Op::Ge => (a >= b).into(),
            Op::Eq | Op::Ne => unreachable!(),
        }),
        (Op::Lt, Value::Str(a), Value::Str(b)) => Ok(Value::Bool(a < b)),
        (Op::Add, Value::Str(a), b) => Ok(format!("{a}{b}").into()),
        (Op::Add, Value::List(a), Value::List(b)) => {
            let joined: Vec<Value> = a.borrow().iter().chain(b.borrow().iter()).cloned().collect();
            Ok(Value::list(joined))
        }
        _ => Err(format!("cannot apply {op:?} to {} and {}", l.kind(), r.kind())),
    }
}

fn native_print(interp: &mut Interp, args: Vec<Value>) -> Result<Value, String> {
    {
        let line: Vec<String> = args.iter().map(ToString::to_string).collect();
        writeln!(interp.output, "{}", line.join(" ")).map_err(|e| e.to_string())?;
        Ok(Value::Nil)
    }
}

fn native_len(_: &mut Interp, args: Vec<Value>) -> Result<Value, String> {
    match args.first() {
        Some(Value::List(l)) => Ok((l.borrow().len() as f64).into()),
        Some(Value::Str(s)) => Ok((s.chars().count() as f64).into()),
        Some(Value::Map(m)) => Ok((m.borrow().len() as f64).into()),
        _ => Err("expected a list, string or map".to_string()),
    }
}

fn native_push(_: &mut Interp, mut args: Vec<Value>) -> Result<Value, String> {
    {
        let v = args.pop().ok_or("missing value")?;
        match args.pop() {
            Some(Value::List(l)) => {
                l.borrow_mut().push(v);
                Ok(Value::Nil)
            }
            _ => Err("expected a list".into()),
        }
    }
}

fn native_map(interp: &mut Interp, args: Vec<Value>) -> Result<Value, String> {
    {
        let [Value::List(items), f] = &args[..] else { return Err("expected a list and a function".into()) };
        let items = items.borrow().clone();
        let mut out = Vec::new();
        for v in items {
            out.push(interp.call(f, vec![v], 0).map_err(|e| e.message)?);
        }
        Ok(Value::list(out))
    }
}

fn native_sort(_: &mut Interp, args: Vec<Value>) -> Result<Value, String> {
    match args.as_slice() {
        [Value::List(l)] => {
            let mut items = l.borrow().clone();
            items.sort_by(|a, b| match (a, b) {
                (Value::Num(a), Value::Num(b)) => a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal),
                _ => a.to_string().cmp(&b.to_string()),
            });
            Ok(Value::list(items))
        }
        _ => Err("expected a list".into()),
    }
}

fn native_str(_: &mut Interp, args: Vec<Value>) -> Result<Value, String> {
    Ok(args.iter().map(|v| v.to_string()).collect::<String>().into())
}

fn native_floor(_: &mut Interp, args: Vec<Value>) -> Result<Value, String> {
    match args[..] {
        [Value::Num(n)] => Ok(n.floor().into()),
        _ => Err("expected a number".into()),
    }
}

fn native_fail(_: &mut Interp, args: Vec<Value>) -> Result<Value, String> {
    Err(args.first().map_or("failed".to_string(), |v| v.to_string()))
}

fn natives() -> Vec<(&'static str, NativeFn)> {
    vec![
    ("print", native_print),
    ("len", native_len),
    ("push", native_push),
    ("map", native_map),
    ("sort", native_sort),
    ("str", native_str),
    ("floor", native_floor),
    ("fail", native_fail),
    ]
}

const PROGRAMS: &[(&str, &str)] = &[
    ("counter", r#"
        fn counter(start) {
            let n = start;
            return { next: fn() { n = n + 1; return n; }, reset: fn() { n = start; } };
        }
        let a = counter(10);
        let b = counter(0);
        a.next(); a.next(); b.next();
        print(a.next(), b.next());
        a.reset();
        print("after reset", a.next());
    "#),
    ("higher order", r#"
        let compose = fn(f, g) -> fn(x) -> g(f(x));
        let inc = fn(x) -> x + 1;
        let twice = fn(f) -> compose(f, f);
        print(map([1, 2, 3], twice(twice(inc))));
        print(inc, compose, len);
    "#),
    ("data", r#"
        let words = ["pear", "fig", "apple", "fig", "pear", "fig"];
        let count = {};
        for w in words { count[w] = (count[w] or 0) + 1; }
        for k in count { print(k, count[k]); }
        print(sort(words), count);
        let m = [[1, 2], [3, 4]];
        m[1][0] = 30.5;
        print(m, m[-1][1], m == [[1, 2], [30.5, 4]]);
    "#),
    ("loops", r#"
        let total = 0;
        for i in 0..100 {
            if i % 2 == 0 { continue; }
            if i > 20 { break; }
            total = total + i;
        }
        print("total", total);
        let i = 0;
        while true { i = i + 1; if i * i > 50 { break; } }
        print("root", i, floor(7.9), 1 / 4, -3 % 5);
    "#),
    ("name error", "let x = 1;\nfn f() { return y; }\nf();"),
    ("type error", "let l = [1];\nl + 1;"),
    ("index error", "let l = [1, 2];\nprint(l[5]);"),
    ("overflow", "fn f(n) { return f(n + 1); }\nf(0);"),
    ("user error", "fn check(x) { if x > 2 { fail(\"too big: \" + x); } }\nfor i in 0..9 { check(i); }"),
    ("syntax error", "let x = (1 + ;"),
    ("open block", "fn f() { let x = 1;"),
    ("bad string", "let s = \"abc"),
];

fn once() {
    let n: u32 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(15);
    for (name, src) in PROGRAMS {
        let mut interp = Interp::new();
        let result = interp.run(src);
        println!("== {name} ({} calls)", interp.calls);
        print!("{}", interp.output);
        if let Err(e) = result {
            println!("{e}");
        }
    }
    let mut interp = Interp::new();
    let src = format!(
        "fn fib(n) {{ if n < 2 {{ return n; }} return fib(n - 1) + fib(n - 2); }}\n\
         let xs = [];\nfor i in 0..{n} {{ push(xs, fib(i)); }}\nxs;"
    );
    match interp.run(&src) {
        Ok(v) => println!("{v} after {} calls", interp.calls),
        Err(e) => println!("{e}"),
    }
}

fn eval(src: &str) -> String {
    match Interp::new().run(src) {
        Ok(v) => v.to_string(),
        Err(e) => format!("{:?}: {}", e.kind, e.message),
    }
}

#[test]
fn arithmetic() {
    assert_eq!(eval("1 + 2 * 3 - 4 / 2;"), "5");
    assert_eq!(eval("(1 + 2) * -3;"), "-9");
    assert_eq!(eval("1.5 + 0.25;"), "1.75");
}

#[test]
fn closures_share_state() {
    assert_eq!(eval("let n = 0; let f = fn() { n = n + 1; }; f(); f(); n;"), "2");
}

#[test]
fn short_circuit() {
    assert_eq!(eval("nil and missing;"), "nil");
    assert_eq!(eval("1 or missing;"), "1");
}

#[test]
fn strings() {
    assert_eq!(eval(r#""a\n" + 1 + true;"#), "a\n1true");
    assert_eq!(eval(r#"["x", 1];"#), "[\"x\", 1]");
}

#[test]
fn errors_have_lines() {
    let e = Interp::new().run("let a = 1;\n\nb;").err().unwrap();
    assert_eq!(e.line, 3);
    assert_eq!(e.kind, ErrorKind::Name);
}

#[test]
fn recursion_limit() {
    assert_eq!(eval("fn f() { return f(); } f();"), "Limit: stack overflow");
}

#[test]
fn lexer_counts_lines() {
    let toks: Vec<_> = Lexer::new("a # note\n1..2").map(|t| t.unwrap()).collect();
    assert_eq!(toks.len(), 4);
    assert_eq!((toks[0].line, toks[3].line), (1, 2));
    assert_eq!(toks[2].tok, Tok::Op(".."));
}
fn main() { for _ in 0..300 { let _ = once(); } }
