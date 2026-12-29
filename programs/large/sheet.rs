//! Spreadsheet engine: cells, formulas, dependency tracking and incremental recalculation.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;
use std::ops::{Add, Div, Mul, Sub};
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellRef {
    pub row: u32,
    pub col: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefError(String);

impl fmt::Display for RefError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid cell reference: {}", self.0)
    }
}

impl std::error::Error for RefError {}

impl FromStr for CellRef {
    type Err = RefError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let fail = || RefError(s.to_string());
        let split = s.bytes().position(|b| b.is_ascii_digit()).ok_or_else(fail)?;
        let (letters, digits) = s.split_at(split);
        if letters.is_empty() || letters.len() > 3 {
            return Err(fail());
        }
        let mut col = 0u32;
        for b in letters.bytes() {
            if !b.is_ascii_uppercase() {
                return Err(fail());
            }
            col = col * 26 + u32::from(b - b'A') + 1;
        }
        let row: u32 = digits.parse().map_err(|_| fail())?;
        if row == 0 {
            return Err(fail());
        }
        Ok(CellRef { row: row - 1, col: col - 1 })
    }
}

impl fmt::Display for CellRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", column_name(self.col), self.row + 1)
    }
}

fn column_name(mut col: u32) -> String {
    let mut bytes = Vec::new();
    loop {
        bytes.push(b'A' + (col % 26) as u8);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    bytes.reverse();
    String::from_utf8(bytes).expect("letters are ascii")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    from: CellRef,
    to: CellRef,
}

impl Range {
    fn new(a: CellRef, b: CellRef) -> Self {
        Range {
            from: CellRef { row: a.row.min(b.row), col: a.col.min(b.col) },
            to: CellRef { row: a.row.max(b.row), col: a.col.max(b.col) },
        }
    }

    fn cells(self) -> impl Iterator<Item = CellRef> {
        (self.from.row..=self.to.row)
            .flat_map(move |row| (self.from.col..=self.to.col).map(move |col| CellRef { row, col }))
    }

    fn len(&self) -> usize {
        ((self.to.row - self.from.row + 1) * (self.to.col - self.from.col + 1)) as usize
    }
}

/// Money and fractions are kept exactly, as a reduced fraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ratio {
    num: i64,
    den: i64,
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}

impl Ratio {
    pub const ZERO_NUM: i64 = 0;

    pub fn new(num: i64, den: i64) -> Option<Ratio> {
        if den == 0 {
            return None;
        }
        let g = gcd(num, den).max(1) * den.signum();
        Some(Ratio { num: num / g, den: den / g })
    }

    fn int(n: i64) -> Ratio {
        Ratio { num: n, den: 1 }
    }

    fn is_int(self) -> bool {
        self.den == 1
    }

    fn to_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }

    fn floor(self) -> i64 {
        self.num.div_euclid(self.den)
    }

    fn pow(self, exp: u32) -> Ratio {
        (0..exp).fold(Ratio::int(1), |acc, _| acc * self)
    }
}

impl Add for Ratio {
    type Output = Ratio;
    fn add(self, o: Ratio) -> Ratio {
        Ratio::new(self.num * o.den + o.num * self.den, self.den * o.den).unwrap()
    }
}

impl Sub for Ratio {
    type Output = Ratio;
    fn sub(self, o: Ratio) -> Ratio {
        Ratio::new(self.num * o.den - o.num * self.den, self.den * o.den).unwrap()
    }
}

impl Mul for Ratio {
    type Output = Ratio;
    fn mul(self, o: Ratio) -> Ratio {
        Ratio::new(self.num * o.num, self.den * o.den).unwrap()
    }
}

impl Div for Ratio {
    type Output = Option<Ratio>;
    fn div(self, o: Ratio) -> Option<Ratio> {
        Ratio::new(self.num * o.den, self.den * o.num)
    }
}

impl PartialOrd for Ratio {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Ratio {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.num * other.den).cmp(&(other.num * self.den))
    }
}

impl std::iter::Sum for Ratio {
    fn sum<I: Iterator<Item = Ratio>>(iter: I) -> Ratio {
        iter.fold(Ratio::int(Ratio::ZERO_NUM), |a, b| a + b)
    }
}

impl fmt::Display for Ratio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_int() {
            return write!(f, "{}", self.num);
        }
        let digits = f.precision().unwrap_or(4);
        let text = format!("{:.*}", digits, self.to_f64());
        f.write_str(text.trim_end_matches('0'))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CellError {
    DivZero,
    Value,
    Name,
    Cycle,
    Ref,
}

impl fmt::Display for CellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CellError::DivZero => "#DIV/0!",
            CellError::Value => "#VALUE!",
            CellError::Name => "#NAME?",
            CellError::Cycle => "#CYCLE!",
            CellError::Ref => "#REF!",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Value {
    #[default]
    Empty,
    Number(Ratio),
    Text(String),
    Bool(bool),
    Error(CellError),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Empty => Ok(()),
            Value::Number(r) => write!(f, "{r:.2}"),
            Value::Text(s) => f.write_str(s),
            Value::Bool(b) => f.write_str(if *b { "TRUE" } else { "FALSE" }),
            Value::Error(e) => e.fmt(f),
        }
    }
}

impl Value {
    fn number(&self) -> Result<Ratio, CellError> {
        match self {
            Value::Empty => Ok(Ratio::int(0)),
            Value::Number(r) => Ok(*r),
            Value::Bool(b) => Ok(Ratio::int(i64::from(*b))),
            Value::Text(_) => Err(CellError::Value),
            Value::Error(e) => Err(*e),
        }
    }

    fn parse_literal(text: &str) -> Value {
        let t = text.trim();
        if t.is_empty() {
            return Value::Empty;
        }
        match t {
            "TRUE" => return Value::Bool(true),
            "FALSE" => return Value::Bool(false),
            _ => {}
        }
        parse_decimal(t).map_or_else(|| Value::Text(text.to_string()), Value::Number)
    }
}

fn parse_decimal(t: &str) -> Option<Ratio> {
    let (neg, t) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t),
    };
    let (t, percent) = t.strip_suffix('%').map_or((t, false), |t| (t, true));
    let (whole, frac) = t.split_once('.').unwrap_or((t, ""));
    if whole.is_empty() || !whole.chars().chain(frac.chars()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    let digits: i64 = format!("{whole}{frac}").parse().ok()?;
    let den = 10i64.checked_pow(frac.len() as u32)? * if percent { 100 } else { 1 };
    Ratio::new(if neg { -digits } else { digits }, den)
}

// ---------------------------------------------------------------- formulas --

#[derive(Debug, Clone, PartialEq)]
enum Expr {
    Const(Value),
    Cell(CellRef),
    Area(Range),
    Unary(char, Box<Expr>),
    Binary { op: Op, lhs: Box<Expr>, rhs: Box<Expr> },
    Call { func: Func, args: Vec<Expr> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Concat,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}

impl Op {
    fn power(self) -> (u8, u8) {
        match self {
            Op::Eq | Op::Ne | Op::Lt | Op::Gt | Op::Le | Op::Ge => (1, 2),
            Op::Concat => (3, 4),
            Op::Add | Op::Sub => (5, 6),
            Op::Mul | Op::Div => (7, 8),
            Op::Pow => (10, 9),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Func {
    Sum,
    Average,
    Min,
    Max,
    Count,
    If,
    Round,
    Len,
    Upper,
    And,
    Or,
    Lookup,
}

impl FromStr for Func {
    type Err = FormulaError;

    fn from_str(s: &str) -> Result<Func, FormulaError> {
        Ok(match s {
            "SUM" => Func::Sum,
            "AVERAGE" | "AVG" => Func::Average,
            "MIN" => Func::Min,
            "MAX" => Func::Max,
            "COUNT" => Func::Count,
            "IF" => Func::If,
            "ROUND" => Func::Round,
            "LEN" => Func::Len,
            "UPPER" => Func::Upper,
            "AND" => Func::And,
            "OR" => Func::Or,
            "VLOOKUP" => Func::Lookup,
            _ => return Err(FormulaError::UnknownFunction(s.to_owned())),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum FormulaError {
    Unexpected(Option<char>, usize),
    UnknownFunction(String),
    BadRef(RefError),
    BadNumber(String),
}

impl From<RefError> for FormulaError {
    fn from(e: RefError) -> Self {
        FormulaError::BadRef(e)
    }
}

impl fmt::Display for FormulaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unexpected(Some(c), at) => write!(f, "unexpected '{c}' at column {at}"),
            Self::Unexpected(None, _) => write!(f, "formula ends too early"),
            Self::UnknownFunction(name) => write!(f, "unknown function {name}"),
            Self::BadRef(e) => write!(f, "{e}"),
            Self::BadNumber(n) => write!(f, "bad number {n}"),
        }
    }
}

struct FormulaParser<'a> {
    text: &'a [u8],
    pos: usize,
}

impl<'a> FormulaParser<'a> {
    fn parse(text: &'a str) -> Result<Expr, FormulaError> {
        let mut p = FormulaParser { text: text.as_bytes(), pos: 0 };
        let e = p.expr(0)?;
        match p.peek() {
            None => Ok(e),
            Some(_) => Err(p.unexpected()),
        }
    }

    fn peek(&mut self) -> Option<u8> {
        while self.text.get(self.pos).is_some_and(u8::is_ascii_whitespace) {
            self.pos += 1;
        }
        self.text.get(self.pos).copied()
    }

    fn unexpected(&self) -> FormulaError {
        FormulaError::Unexpected(self.text.get(self.pos).map(|b| *b as char), self.pos + 1)
    }

    fn expect(&mut self, b: u8) -> Result<(), FormulaError> {
        if self.peek() == Some(b) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.unexpected())
        }
    }

    fn slice_while(&mut self, pred: impl Fn(u8) -> bool) -> &'a str {
        let start = self.pos;
        while self.pos < self.text.len() && pred(self.text[self.pos]) {
            self.pos += 1;
        }
        std::str::from_utf8(&self.text[start..self.pos]).unwrap_or("")
    }

    fn operator(&mut self) -> Option<(Op, usize)> {
        let first = self.peek()?;
        let second = self.text.get(self.pos + 1).copied();
        Some(match (first, second) {
            (b'<', Some(b'>')) => (Op::Ne, 2),
            (b'<', Some(b'=')) => (Op::Le, 2),
            (b'>', Some(b'=')) => (Op::Ge, 2),
            (b'<', _) => (Op::Lt, 1),
            (b'>', _) => (Op::Gt, 1),
            (b'=', _) => (Op::Eq, 1),
            (b'&', _) => (Op::Concat, 1),
            (b'+', _) => (Op::Add, 1),
            (b'-', _) => (Op::Sub, 1),
            (b'*', _) => (Op::Mul, 1),
            (b'/', _) => (Op::Div, 1),
            (b'^', _) => (Op::Pow, 1),
            _ => return None,
        })
    }

    fn expr(&mut self, min: u8) -> Result<Expr, FormulaError> {
        let mut lhs = self.prefix()?;
        while let Some((op, width)) = self.operator() {
            let (left, right) = op.power();
            if left < min {
                break;
            }
            self.pos += width;
            let rhs = self.expr(right)?;
            lhs = Expr::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs) };
        }
        Ok(lhs)
    }

    fn prefix(&mut self) -> Result<Expr, FormulaError> {
        match self.peek() {
            Some(sign @ (b'-' | b'+')) => {
                self.pos += 1;
                Ok(Expr::Unary(char::from(sign), Box::new(self.expr(9)?)))
            }
            Some(b'(') => {
                self.pos += 1;
                let e = self.expr(0)?;
                self.expect(b')')?;
                Ok(e)
            }
            Some(b'"') => {
                self.pos += 1;
                let s = self.slice_while(|b| b != b'"').to_string();
                self.expect(b'"')?;
                Ok(Expr::Const(Value::Text(s)))
            }
            Some(b'0'..=b'9') => {
                let s = self.slice_while(|b| b.is_ascii_digit() || b == b'.' || b == b'%');
                let n = parse_decimal(s).ok_or_else(|| FormulaError::BadNumber(s.to_string()))?;
                Ok(Expr::Const(Value::Number(n)))
            }
            Some(b'A'..=b'Z') => {
                let word = self.slice_while(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
                match (word, self.peek()) {
                    (_, Some(b'(')) => {
                        self.pos += 1;
                        let func = word.parse::<Func>()?;
                        let mut args = Vec::new();
                        if self.peek() != Some(b')') {
                            loop {
                                args.push(self.expr(0)?);
                                if self.peek() != Some(b',') {
                                    break;
                                }
                                self.pos += 1;
                            }
                        }
                        self.expect(b')')?;
                        Ok(Expr::Call { func, args })
                    }
                    ("TRUE", _) => Ok(Expr::Const(Value::Bool(true))),
                    ("FALSE", _) => Ok(Expr::Const(Value::Bool(false))),
                    (_, Some(b':')) => {
                        self.pos += 1;
                        let to = self.slice_while(|b| b.is_ascii_alphanumeric());
                        Ok(Expr::Area(Range::new(word.parse()?, to.parse()?)))
                    }
                    _ => Ok(Expr::Cell(word.parse()?)),
                }
            }
            _ => Err(self.unexpected()),
        }
    }
}

impl Expr {
    fn visit_refs(&self, f: &mut dyn FnMut(CellRef)) {
        match self {
            Expr::Const(_) => {}
            Expr::Cell(c) => f(*c),
            Expr::Area(r) => r.cells().for_each(f),
            Expr::Unary(_, e) => e.visit_refs(f),
            Expr::Binary { lhs, rhs, .. } => {
                lhs.visit_refs(f);
                rhs.visit_refs(f);
            }
            Expr::Call { args, .. } => args.iter().for_each(|a| a.visit_refs(f)),
        }
    }
}

// ------------------------------------------------------------------- sheet --

#[derive(Debug, Clone, Default)]
struct Cell {
    source: String,
    formula: Option<Expr>,
    value: Value,
}

#[derive(Debug, Default)]
pub struct Sheet {
    cells: BTreeMap<CellRef, Cell>,
    dependents: HashMap<CellRef, BTreeSet<CellRef>>,
    evaluations: usize,
}

type Eval = Result<Value, CellError>;

impl Sheet {
    pub fn new() -> Self {
        Sheet::default()
    }

    pub fn value(&self, at: CellRef) -> &Value {
        const EMPTY: &Value = &Value::Empty;
        self.cells.get(&at).map_or(EMPTY, |c| &c.value)
    }

    pub fn get(&self, name: &str) -> String {
        match name.parse() {
            Ok(at) => self.value(at).to_string(),
            Err(e) => e.to_string(),
        }
    }

    pub fn set(&mut self, name: &str, text: &str) -> Result<usize, FormulaError> {
        let at: CellRef = name.parse()?;
        let formula = match text.strip_prefix('=') {
            Some(body) => Some(FormulaParser::parse(body)?),
            None => None,
        };
        self.unlink(at);
        if let Some(e) = &formula {
            e.visit_refs(&mut |dep| {
                self.dependents.entry(dep).or_default().insert(at);
            });
        }
        let value = if formula.is_none() { Value::parse_literal(text) } else { Value::Empty };
        self.cells.insert(at, Cell { source: text.to_string(), formula, value });
        Ok(self.recalculate(at))
    }

    fn unlink(&mut self, at: CellRef) {
        let Some(Cell { formula: Some(old), .. }) = self.cells.get(&at) else { return };
        let mut deps = HashSet::new();
        old.visit_refs(&mut |d| {
            deps.insert(d);
        });
        for d in deps {
            if let Some(set) = self.dependents.get_mut(&d) {
                set.remove(&at);
                if set.is_empty() {
                    self.dependents.remove(&d);
                }
            }
        }
    }

    /// Recalculates `start` and everything that depends on it, in dependency order.
    fn recalculate(&mut self, start: CellRef) -> usize {
        let mut affected = BTreeSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(at) = queue.pop_front() {
            for &d in self.dependents.get(&at).into_iter().flatten() {
                if affected.insert(d) {
                    queue.push_back(d);
                }
            }
        }
        let mut waiting: HashMap<CellRef, usize> = affected.iter().map(|&c| (c, 0)).collect();
        for at in &affected {
            for d in self.dependents.get(at).into_iter().flatten() {
                *waiting.get_mut(d).expect("dependents are affected") += 1;
            }
        }
        let mut ready: VecDeque<CellRef> = affected.iter().copied().filter(|c| waiting[c] == 0).collect();
        let mut done = 0;
        while let Some(at) = ready.pop_front() {
            affected.remove(&at);
            self.evaluate(at);
            done += 1;
            for d in self.dependents.get(&at).into_iter().flatten() {
                let n = waiting.get_mut(d).unwrap();
                *n -= 1;
                if *n == 0 {
                    ready.push_back(*d);
                }
            }
        }
        // What is left lies on a cycle or behind one.
        for at in affected {
            if let Some(cell) = self.cells.get_mut(&at) {
                cell.value = Value::Error(CellError::Cycle);
            }
        }
        done
    }

    fn evaluate(&mut self, at: CellRef) {
        let Some(cell) = self.cells.get(&at) else { return };
        let Some(formula) = &cell.formula else { return };
        let value = self.eval(formula).unwrap_or_else(Value::Error);
        self.evaluations += 1;
        if let Some(cell) = self.cells.get_mut(&at) {
            cell.value = value;
        }
    }

    fn eval(&self, e: &Expr) -> Eval {
        match e {
            Expr::Const(v) => Ok(v.clone()),
            Expr::Cell(c) => match self.value(*c) {
                Value::Error(e) => Err(*e),
                v => Ok(v.clone()),
            },
            Expr::Area(_) => Err(CellError::Value),
            Expr::Unary('-', e) => {
                let n = self.eval(e)?.number()?;
                Ok(Value::Number(Ratio::int(0) - n))
            }
            Expr::Unary(_, e) => self.eval(e),
            Expr::Binary { op, lhs, rhs } => self.binary(*op, self.eval(lhs)?, self.eval(rhs)?),
            Expr::Call { func, args } => self.call(*func, args),
        }
    }

    fn binary(&self, op: Op, a: Value, b: Value) -> Eval {
        let order = |a: &Value, b: &Value| -> Result<std::cmp::Ordering, CellError> {
            match (a, b) {
                (Value::Text(x), Value::Text(y)) => Ok(x.to_lowercase().cmp(&y.to_lowercase())),
                _ => Ok(a.number()?.cmp(&b.number()?)),
            }
        };
        let num = |r: Ratio| Ok(Value::Number(r));
        match op {
            Op::Add => num(a.number()? + b.number()?),
            Op::Sub => num(a.number()? - b.number()?),
            Op::Mul => num(a.number()? * b.number()?),
            Op::Div => (a.number()? / b.number()?).map(Value::Number).ok_or(CellError::DivZero),
            Op::Pow => {
                let exp = b.number()?;
                match u32::try_from(exp.num) {
                    Ok(e) if exp.is_int() && e <= 16 => num(a.number()?.pow(e)),
                    _ => Err(CellError::Value),
                }
            }
            Op::Concat => Ok(Value::Text(format!("{a}{b}"))),
            Op::Eq => Ok(Value::Bool(order(&a, &b)?.is_eq())),
            Op::Ne => Ok(Value::Bool(order(&a, &b)?.is_ne())),
            Op::Lt => Ok(Value::Bool(order(&a, &b)?.is_lt())),
            Op::Gt => Ok(Value::Bool(order(&a, &b)?.is_gt())),
            Op::Le => Ok(Value::Bool(order(&a, &b)?.is_le())),
            Op::Ge => Ok(Value::Bool(order(&a, &b)?.is_ge())),
        }
    }

    /// All numbers in the arguments; text in areas is skipped, as other spreadsheets do.
    fn numbers(&self, args: &[Expr]) -> Result<Vec<Ratio>, CellError> {
        let mut out = Vec::new();
        for a in args {
            match a {
                Expr::Area(r) => {
                    out.reserve(r.len());
                    for c in r.cells() {
                        match self.value(c) {
                            Value::Number(n) => out.push(*n),
                            Value::Error(e) => return Err(*e),
                            _ => {}
                        }
                    }
                }
                other => out.push(self.eval(other)?.number()?),
            }
        }
        Ok(out)
    }

    fn call(&self, func: Func, args: &[Expr]) -> Eval {
        let arity = |n: std::ops::RangeInclusive<usize>| {
            if n.contains(&args.len()) { Ok(()) } else { Err(CellError::Name) }
        };
        match func {
            Func::Sum => Ok(Value::Number(self.numbers(args)?.into_iter().sum())),
            Func::Count => Ok(Value::Number(Ratio::int(self.numbers(args)?.len() as i64))),
            Func::Average => {
                let v = self.numbers(args)?;
                let total: Ratio = v.iter().copied().sum();
                (total / Ratio::int(v.len() as i64)).map(Value::Number).ok_or(CellError::DivZero)
            }
            Func::Min | Func::Max => {
                let v = self.numbers(args)?.into_iter();
                let best = if func == Func::Min { v.min() } else { v.max() };
                Ok(best.map_or(Value::Empty, Value::Number))
            }
            Func::If => {
                arity(2..=3)?;
                let cond = self.eval(&args[0])?.number()? != Ratio::int(0);
                match (cond, args.get(2)) {
                    (true, _) => self.eval(&args[1]),
                    (false, Some(e)) => self.eval(e),
                    (false, None) => Ok(Value::Bool(false)),
                }
            }
            Func::Round => {
                arity(1..=2)?;
                let digits = match args.get(1) {
                    Some(d) => self.eval(d)?.number()?.floor().clamp(0, 9) as u32,
                    None => 0,
                };
                let scale = Ratio::int(10i64.pow(digits));
                let x = self.eval(&args[0])?.number()? * scale;
                let half = Ratio { num: 1, den: 2 };
                let rounded = Ratio::int((x + half).floor());
                (rounded / scale).map(Value::Number).ok_or(CellError::Value)
            }
            Func::Len => {
                arity(1..=1)?;
                let n = self.eval(&args[0])?.to_string().chars().count();
                Ok(Value::Number(Ratio::int(n as i64)))
            }
            Func::Upper => {
                arity(1..=1)?;
                Ok(Value::Text(self.eval(&args[0])?.to_string().to_uppercase()))
            }
            Func::And | Func::Or => {
                let mut acc = func == Func::And;
                for n in self.numbers(args)? {
                    let b = n.num != 0;
                    acc = if func == Func::And { acc && b } else { acc || b };
                }
                Ok(Value::Bool(acc))
            }
            Func::Lookup => {
                arity(3..=3)?;
                let key = self.eval(&args[0])?;
                let Expr::Area(area) = &args[1] else { return Err(CellError::Value) };
                let offset = self.eval(&args[2])?.number()?.floor();
                if offset < 1 || offset > i64::from(area.to.col - area.from.col) + 1 {
                    return Err(CellError::Ref);
                }
                (area.from.row..=area.to.row)
                    .find(|&row| *self.value(CellRef { row, col: area.from.col }) == key)
                    .map(|row| self.value(CellRef { row, col: area.from.col + offset as u32 - 1 }).clone())
                    .ok_or(CellError::Ref)
            }
        }
    }

    pub fn render(&self) -> String {
        let (rows, cols) = self
            .cells
            .keys()
            .fold((0, 0), |(r, c), k| (r.max(k.row + 1), c.max(k.col + 1)));
        let widths: Vec<usize> = (0..cols)
            .map(|col| {
                (0..rows)
                    .map(|row| self.value(CellRef { row, col }).to_string().chars().count())
                    .max()
                    .unwrap_or_default()
                    .max(3)
            })
            .collect();
        let mut out = String::from("    ");
        for (i, w) in widths.iter().enumerate() {
            out.push_str(&format!(" {:^w$}", column_name(i as u32), w = *w));
        }
        out.push('\n');
        for row in 0..rows {
            out.push_str(&format!("{:>4}", row + 1));
            for (col, w) in widths.iter().copied().enumerate() {
                let v = self.value(CellRef { row, col: col as u32 });
                let text = v.to_string();
                match v {
                    Value::Number(_) => out.push_str(&format!(" {text:>w$}")),
                    Value::Bool(_) | Value::Error(_) => out.push_str(&format!(" {text:^w$}")),
                    _ => out.push_str(&format!(" {text:<w$}")),
                }
            }
            while out.ends_with(' ') {
                out.pop();
            }
            out.push('\n');
        }
        out
    }

    fn formulas(&self) -> impl Iterator<Item = (&CellRef, &str)> + '_ {
        self.cells.iter().filter(|(_, c)| c.formula.is_some()).map(|(r, c)| (r, c.source.as_str()))
    }
}

fn invoice() -> Result<Sheet, FormulaError> {
    let mut s = Sheet::new();
    let rows = [
        ["Item", "Qty", "Price", "Total"],
        ["Paper", "12", "3.50", "=B2*C2"],
        ["Ink", "2", "19.99", "=B3*C3"],
        ["Desk", "1", "249", "=B4*C4"],
        ["Sum", "=SUM(B2:B4)", "", "=SUM(D2:D4)"],
        ["Tax", "", "7.5%", "=ROUND(D5*C6, 2)"],
        ["Due", "", "", "=D5+D6"],
    ];
    for (r, row) in rows.iter().enumerate() {
        for (c, text) in row.iter().enumerate() {
            if !text.is_empty() {
                let name = CellRef { row: r as u32, col: c as u32 }.to_string();
                s.set(&name, text)?;
            }
        }
    }
    Ok(s)
}

fn heavy(n: u32) -> Result<(usize, String), FormulaError> {
    let mut s = Sheet::new();
    for i in 1..=n {
        s.set(&format!("A{i}"), &(i * 7 % 101).to_string())?;
        let f = if i == 1 { "=A1".to_string() } else { format!("=MAX(A{i}, B{}) + A{i} - {}", i - 1, i % 3) };
        s.set(&format!("B{i}"), &f)?;
    }
    for i in 0..10 {
        s.set("A1", &format!("{i}.5"))?;
    }
    s.set("C1", &format!("=SUM(B1:B{n})"))?;
    Ok((s.evaluations, s.get("C1")))
}

fn main() {
    let scale: u32 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(50);
    let mut sheet = invoice().expect("the invoice is valid");
    println!("{}", sheet.render());
    for (cell, text) in [
        ("B2", "20"),
        ("E1", "=IF(D7>400, \"large\", \"small\")"),
        ("E2", "=VLOOKUP(\"Ink\", A2:D4, 4)"),
        ("E3", "=UPPER(A2 & \"-\" & A3)"),
        ("E4", "=AVERAGE(B2:B4)"),
        ("E5", "=2^3^2 - -1"),
        ("E6", "=1/0 + 1"),
        ("E7", "=A1 + 1"),
        ("F1", "=F2+1"),
        ("F2", "=F3"),
        ("F3", "=F1*2"),
        ("F4", "=F3 + 1"),
        ("F5", "=AND(B2>1, C2<100) = OR(FALSE, TRUE)"),
        ("F6", "=MIN(D2:D4) & \" / \" & COUNT(A1:D7)"),
        ("C3", "=NOPE(1)"),
        ("C3", "=1 + "),
        ("C3", "=(1 ; 2)"),
        ("C3", "=ABCD5"),
        ("3C", "5"),
    ] {
        match sheet.set(cell, text) {
            Ok(n) => println!("{cell} <- {text}: {n} cells recalculated, now {}", sheet.get(cell)),
            Err(e) => println!("{cell} <- {text}: {e}"),
        }
    }
    println!("{}", sheet.render());
    println!("breaking the cycle: {}", sheet.set("F3", "10").unwrap_or(0));
    println!("F1..F4 = {:?}", ["F1", "F2", "F3", "F4"].map(|c| sheet.get(c)));
    let longest = sheet.formulas().max_by_key(|(_, s)| s.len());
    if let Some((at, text)) = longest {
        println!("longest formula: {at} {text}");
    }
    match heavy(scale) {
        Ok((n, total)) => println!("{n} evaluations, total {total}"),
        Err(e) => println!("{e}"),
    }
}

fn at(s: &str) -> CellRef {
    s.parse().unwrap()
}

#[test]
fn references() {
    assert_eq!(at("A1"), CellRef { row: 0, col: 0 });
    assert_eq!(at("AA10"), CellRef { row: 9, col: 26 });
    for name in ["Z9", "AZ1", "BA77", "ZZ3", "AAA1"] {
        assert_eq!(at(name).to_string(), name);
    }
    assert!("A0".parse::<CellRef>().is_err());
    assert_eq!("a1".parse::<CellRef>(), Err(RefError("a1".into())));
}

#[test]
fn ratios() {
    let third = Ratio::new(1, 3).unwrap();
    assert_eq!(third + third + third, Ratio::int(1));
    assert_eq!(Ratio::new(2, -4), Ratio::new(-1, 2));
    assert_eq!(third / Ratio::int(0), None);
    assert!(third < Ratio::new(1, 2).unwrap());
    assert_eq!(format!("{third:.3}"), "0.333");
}

#[test]
fn ranges() {
    let r = Range::new(at("B3"), at("A1"));
    assert_eq!(r.len(), 6);
    assert_eq!(r.cells().last(), Some(at("B3")));
}

#[test]
fn recalculates_dependents() {
    let mut s = invoice().unwrap();
    assert_eq!(s.get("D7"), "355.8");
    assert_eq!(s.set("B2", "0").unwrap(), 6);
    assert_eq!(s.get("D7"), "310.65");
}

#[test]
fn cycles_are_found_and_repaired() {
    let mut s = Sheet::new();
    s.set("A1", "=B1").unwrap();
    s.set("B1", "=A1").unwrap();
    assert_eq!(*s.value(at("A1")), Value::Error(CellError::Cycle));
    s.set("B1", "7").unwrap();
    assert_eq!(s.get("A1"), "7");
}

#[test]
fn unknown_function() {
    assert_eq!(Sheet::new().set("A1", "=FOO(1)").unwrap_err(), FormulaError::UnknownFunction("FOO".to_string()));
}
