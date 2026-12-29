//! A small SQL-like engine: tokenizer, parser, planner and a pull-based executor.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::fmt;

// ---------------------------------------------------------------------------
// Values and errors
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Int(i64),
    Float(f64),
    Text(String),
    Bool(bool),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Null => write!(f, "NULL"),
            Value::Int(i) => write!(f, "{i}"),
            Value::Float(x) => write!(f, "{x:.2}"),
            Value::Text(s) => f.write_str(s),
            Value::Bool(b) => write!(f, "{}", if *b { "true" } else { "false" }),
        }
    }
}

impl Value {
    fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Text(_) => "text",
            Value::Bool(_) => "bool",
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match *self {
            Value::Int(i) => Some(i as f64),
            Value::Float(x) => Some(x),
            _ => None,
        }
    }

    fn rank(&self) -> u8 {
        match self {
            Value::Null => 0,
            Value::Bool(_) => 1,
            Value::Int(_) | Value::Float(_) => 2,
            Value::Text(_) => 3,
        }
    }

    fn total_cmp(&self, other: &Value) -> Ordering {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => a.cmp(b),
            (Value::Text(a), Value::Text(b)) => a.cmp(b),
            (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
            (Value::Null, Value::Null) => Ordering::Equal,
            _ => match (self.as_f64(), other.as_f64()) {
                (Some(a), Some(b)) => a.total_cmp(&b),
                _ => self.rank().cmp(&other.rank()),
            },
        }
    }

    fn key(&self) -> String {
        match self {
            Value::Text(s) => format!("t{s}"),
            Value::Float(x) if x.fract() == 0.0 => format!("n{}", *x as i64),
            Value::Int(i) => format!("n{i}"),
            other => format!("{}:{}", other.type_name(), other),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SqlError {
    Lex { pos: usize, ch: char },
    Parse { expected: String, found: String },
    UnknownTable(String),
    UnknownColumn(String),
    Ambiguous(String),
    Type { op: &'static str, left: &'static str, right: &'static str },
    Arity { table: String, expected: usize, got: usize },
    DivisionByZero,
}

impl fmt::Display for SqlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SqlError::Lex { pos, ch } => write!(f, "unexpected character {ch:?} at {pos}"),
            SqlError::Parse { expected, found } => write!(f, "expected {expected}, found {found}"),
            SqlError::UnknownTable(t) => write!(f, "unknown table '{t}'"),
            SqlError::UnknownColumn(c) => write!(f, "unknown column '{c}'"),
            SqlError::Ambiguous(c) => write!(f, "ambiguous column '{c}'"),
            SqlError::Type { op, left, right } => write!(f, "cannot apply {op} to {left} and {right}"),
            SqlError::Arity { table, expected, got } => {
                write!(f, "table {table} has {expected} columns but {got} values were given")
            }
            SqlError::DivisionByZero => f.write_str("division by zero"),
        }
    }
}

impl std::error::Error for SqlError {}

type Result<T> = std::result::Result<T, SqlError>;

// ---------------------------------------------------------------------------
// Tokens
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Ident(String),
    Keyword(Keyword),
    Int(i64),
    Float(f64),
    Str(String),
    Sym(&'static str),
    Eof,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Keyword {
    Select,
    From,
    Where,
    Join,
    On,
    Group,
    Order,
    By,
    Limit,
    Asc,
    Desc,
    And,
    Or,
    Not,
    As,
    Insert,
    Into,
    Values,
    Create,
    Table,
    Null,
    True,
    False,
    Is,
    Having,
    Update,
    Set,
    Delete,
}

impl Keyword {
    fn parse(word: &str) -> Option<Keyword> {
        use Keyword::*;
        let kw = match word.to_ascii_uppercase().as_str() {
            "SELECT" => Select,
            "FROM" => From,
            "WHERE" => Where,
            "JOIN" => Join,
            "ON" => On,
            "GROUP" => Group,
            "ORDER" => Order,
            "BY" => By,
            "LIMIT" => Limit,
            "ASC" => Asc,
            "DESC" => Desc,
            "AND" => And,
            "OR" => Or,
            "NOT" => Not,
            "AS" => As,
            "INSERT" => Insert,
            "INTO" => Into,
            "VALUES" => Values,
            "CREATE" => Create,
            "TABLE" => Table,
            "NULL" => Null,
            "TRUE" => True,
            "FALSE" => False,
            "IS" => Is,
            "HAVING" => Having,
            "UPDATE" => Update,
            "SET" => Set,
            "DELETE" => Delete,
            _ => return None,
        };
        Some(kw)
    }
}

const SYMBOLS: [&str; 17] = [
    "<=", ">=", "<>", "!=", "(", ")", ",", "*", "+", "-", "/", "%", "=", "<", ">", ".", ";",
];

fn tokenize(src: &str) -> Result<Vec<Token>> {
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(c) = rest.chars().next() {
        if c.is_whitespace() {
            rest = &rest[c.len_utf8()..];
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            let (word, tail) = rest.split_at(end);
            out.push(match Keyword::parse(word) {
                Some(kw) => Token::Keyword(kw),
                None => Token::Ident(word.to_lowercase()),
            });
            rest = tail;
            continue;
        }
        if c.is_ascii_digit() {
            let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
            let (num, tail) = rest.split_at(end);
            let tok = if num.contains('.') {
                num.parse().map(Token::Float).ok()
            } else {
                num.parse().map(Token::Int).ok()
            };
            out.push(tok.ok_or(SqlError::Lex { pos: src.len() - rest.len(), ch: c })?);
            rest = tail;
            continue;
        }
        if c == '\'' {
            let body = &rest[1..];
            let Some(end) = body.find('\'') else {
                return Err(SqlError::Lex { pos: src.len() - rest.len(), ch: c });
            };
            out.push(Token::Str(body[..end].to_string()));
            rest = &body[end + 1..];
            continue;
        }
        match SYMBOLS.iter().find(|s| rest.starts_with(**s)) {
            Some(sym) => {
                out.push(Token::Sym(sym));
                rest = &rest[sym.len()..];
            }
            None => return Err(SqlError::Lex { pos: src.len() - rest.len(), ch: c }),
        }
    }
    out.push(Token::Eof);
    Ok(out)
}

// ---------------------------------------------------------------------------
// Syntax tree
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

impl BinOp {
    fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Eq => "=",
            BinOp::Ne => "<>",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "AND",
            BinOp::Or => "OR",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AggFn {
    Count,
    Sum,
    Avg,
    Min,
    Max,
}

#[derive(Debug, Clone, PartialEq)]
enum Expr {
    Lit(Value),
    Column { table: Option<String>, name: String },
    Slot(usize),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
    Neg(Box<Expr>),
    IsNull { expr: Box<Expr>, negated: bool },
    Agg(AggFn, Option<Box<Expr>>),
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Expr::Lit(Value::Text(s)) => write!(f, "'{s}'"),
            Expr::Lit(v) => write!(f, "{v}"),
            Expr::Column { table: Some(t), name } => write!(f, "{t}.{name}"),
            Expr::Column { table: None, name } => write!(f, "{name}"),
            Expr::Slot(i) => write!(f, "#{i}"),
            Expr::Binary(op, l, r) => write!(f, "({l} {} {r})", op.symbol()),
            Expr::Not(e) => write!(f, "NOT {e}"),
            Expr::Neg(e) => write!(f, "-{e}"),
            Expr::IsNull { expr, negated } => {
                write!(f, "{expr} IS {}NULL", if *negated { "NOT " } else { "" })
            }
            Expr::Agg(a, None) => write!(f, "{}(*)", format!("{a:?}").to_lowercase()),
            Expr::Agg(a, Some(e)) => write!(f, "{}({e})", format!("{a:?}").to_lowercase()),
        }
    }
}

#[derive(Debug, Clone)]
struct SelectItem {
    expr: Expr,
    alias: Option<String>,
}

#[derive(Debug, Clone)]
struct TableRef {
    name: String,
    alias: String,
}

#[derive(Debug, Clone, Default)]
struct Select {
    star: bool,
    items: Vec<SelectItem>,
    from: Option<TableRef>,
    joins: Vec<(TableRef, Expr)>,
    filter: Option<Expr>,
    group_by: Vec<Expr>,
    having: Option<Expr>,
    order_by: Vec<(Expr, bool)>,
    limit: Option<usize>,
}

#[derive(Debug, Clone)]
enum Statement {
    Create { table: String, columns: Vec<String> },
    Insert { table: String, rows: Vec<Vec<Expr>> },
    Update { table: String, sets: Vec<(String, Expr)>, filter: Option<Expr> },
    Delete { table: String, filter: Option<Expr> },
    Select(Box<Select>),
}

// ---------------------------------------------------------------------------
// Parser
// ---------------------------------------------------------------------------

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn new(src: &str) -> Result<Self> {
        Ok(Parser { tokens: tokenize(src)?, pos: 0 })
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn next(&mut self) -> Token {
        let t = self.tokens[self.pos].clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        t
    }

    fn eat_kw(&mut self, kw: Keyword) -> bool {
        let hit = matches!(self.peek(), Token::Keyword(k) if *k == kw);
        if hit {
            self.pos += 1;
        }
        hit
    }

    fn eat_sym(&mut self, sym: &str) -> bool {
        let hit = matches!(self.peek(), Token::Sym(s) if *s == sym);
        if hit {
            self.pos += 1;
        }
        hit
    }

    fn error<T>(&self, expected: impl Into<String>) -> Result<T> {
        Err(SqlError::Parse { expected: expected.into(), found: format!("{:?}", self.peek()) })
    }

    fn expect_kw(&mut self, kw: Keyword) -> Result<()> {
        if self.eat_kw(kw) { Ok(()) } else { self.error(format!("{kw:?}")) }
    }

    fn expect_sym(&mut self, sym: &str) -> Result<()> {
        if self.eat_sym(sym) { Ok(()) } else { self.error(format!("'{sym}'")) }
    }

    fn ident(&mut self) -> Result<String> {
        match self.next() {
            Token::Ident(s) => Ok(s),
            other => Err(SqlError::Parse { expected: "identifier".into(), found: format!("{other:?}") }),
        }
    }

    fn comma_list<T>(&mut self, mut item: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let mut out = vec![item(self)?];
        while self.eat_sym(",") {
            out.push(item(self)?);
        }
        Ok(out)
    }

    fn statement(&mut self) -> Result<Statement> {
        let stmt = match self.next() {
            Token::Keyword(Keyword::Create) => {
                self.expect_kw(Keyword::Table)?;
                let table = self.ident()?;
                self.expect_sym("(")?;
                let columns = self.comma_list(|p| p.ident())?;
                self.expect_sym(")")?;
                Statement::Create { table, columns }
            }
            Token::Keyword(Keyword::Insert) => {
                self.expect_kw(Keyword::Into)?;
                let table = self.ident()?;
                self.expect_kw(Keyword::Values)?;
                let rows = self.comma_list(|p| {
                    p.expect_sym("(")?;
                    let row = p.comma_list(Parser::expr)?;
                    p.expect_sym(")")?;
                    Ok(row)
                })?;
                Statement::Insert { table, rows }
            }
            Token::Keyword(Keyword::Update) => {
                let table = self.ident()?;
                self.expect_kw(Keyword::Set)?;
                let sets = self.comma_list(|p| {
                    let col = p.ident()?;
                    p.expect_sym("=")?;
                    Ok((col, p.additive()?))
                })?;
                let filter = self.opt_where()?;
                Statement::Update { table, sets, filter }
            }
            Token::Keyword(Keyword::Delete) => {
                self.expect_kw(Keyword::From)?;
                let table = self.ident()?;
                let filter = self.opt_where()?;
                Statement::Delete { table, filter }
            }
            Token::Keyword(Keyword::Select) => Statement::Select(Box::new(self.select()?)),
            other => {
                return Err(SqlError::Parse { expected: "statement".into(), found: format!("{other:?}") });
            }
        };
        self.eat_sym(";");
        if *self.peek() != Token::Eof {
            return self.error("end of input");
        }
        Ok(stmt)
    }

    fn opt_where(&mut self) -> Result<Option<Expr>> {
        if self.eat_kw(Keyword::Where) { self.expr().map(Some) } else { Ok(None) }
    }

    fn table_ref(&mut self) -> Result<TableRef> {
        let name = self.ident()?;
        let alias = match self.peek() {
            Token::Ident(a) => {
                let a = a.clone();
                self.pos += 1;
                a
            }
            _ => name.clone(),
        };
        Ok(TableRef { name, alias })
    }

    fn select(&mut self) -> Result<Select> {
        let mut sel = Select::default();
        if self.eat_sym("*") {
            sel.star = true;
        } else {
            sel.items = self.comma_list(|p| {
                let expr = p.expr()?;
                let alias = if p.eat_kw(Keyword::As) { Some(p.ident()?) } else { None };
                Ok(SelectItem { expr, alias })
            })?;
        }
        if self.eat_kw(Keyword::From) {
            sel.from = Some(self.table_ref()?);
            while self.eat_kw(Keyword::Join) {
                let t = self.table_ref()?;
                self.expect_kw(Keyword::On)?;
                let cond = self.expr()?;
                sel.joins.push((t, cond));
            }
        }
        sel.filter = self.opt_where()?;
        if self.eat_kw(Keyword::Group) {
            self.expect_kw(Keyword::By)?;
            sel.group_by = self.comma_list(Parser::expr)?;
        }
        if self.eat_kw(Keyword::Having) {
            sel.having = Some(self.expr()?);
        }
        if self.eat_kw(Keyword::Order) {
            self.expect_kw(Keyword::By)?;
            sel.order_by = self.comma_list(|p| {
                let e = p.expr()?;
                let desc = p.eat_kw(Keyword::Desc);
                if !desc {
                    p.eat_kw(Keyword::Asc);
                }
                Ok((e, desc))
            })?;
        }
        if self.eat_kw(Keyword::Limit) {
            sel.limit = match self.next() {
                Token::Int(n) if n >= 0 => Some(n as usize),
                _ => return self.error("row count"),
            };
        }
        Ok(sel)
    }

    fn expr(&mut self) -> Result<Expr> {
        let mut left = self.conjunction()?;
        while self.eat_kw(Keyword::Or) {
            let right = self.conjunction()?;
            left = Expr::Binary(BinOp::Or, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn conjunction(&mut self) -> Result<Expr> {
        let mut left = self.negation()?;
        while self.eat_kw(Keyword::And) {
            let right = self.negation()?;
            left = Expr::Binary(BinOp::And, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn negation(&mut self) -> Result<Expr> {
        if self.eat_kw(Keyword::Not) {
            return Ok(Expr::Not(Box::new(self.negation()?)));
        }
        self.comparison()
    }

    fn comparison(&mut self) -> Result<Expr> {
        let left = self.additive()?;
        if self.eat_kw(Keyword::Is) {
            let negated = self.eat_kw(Keyword::Not);
            self.expect_kw(Keyword::Null)?;
            return Ok(Expr::IsNull { expr: Box::new(left), negated });
        }
        let op = match self.peek() {
            Token::Sym("=") => BinOp::Eq,
            Token::Sym("<>") | Token::Sym("!=") => BinOp::Ne,
            Token::Sym("<") => BinOp::Lt,
            Token::Sym("<=") => BinOp::Le,
            Token::Sym(">") => BinOp::Gt,
            Token::Sym(">=") => BinOp::Ge,
            _ => return Ok(left),
        };
        self.pos += 1;
        let right = self.additive()?;
        Ok(Expr::Binary(op, Box::new(left), Box::new(right)))
    }

    fn additive(&mut self) -> Result<Expr> {
        let mut left = self.multiplicative()?;
        loop {
            let op = if self.eat_sym("+") {
                BinOp::Add
            } else if self.eat_sym("-") {
                BinOp::Sub
            } else {
                break Ok(left);
            };
            let right = self.multiplicative()?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
    }

    fn multiplicative(&mut self) -> Result<Expr> {
        let mut left = self.unary()?;
        loop {
            let op = match self.peek() {
                Token::Sym("*") => BinOp::Mul,
                Token::Sym("/") => BinOp::Div,
                Token::Sym("%") => BinOp::Rem,
                _ => return Ok(left),
            };
            self.pos += 1;
            let right = self.unary()?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
    }

    fn unary(&mut self) -> Result<Expr> {
        if self.eat_sym("-") {
            return Ok(match self.unary()? {
                Expr::Lit(Value::Int(i)) => Expr::Lit(Value::Int(-i)),
                Expr::Lit(Value::Float(x)) => Expr::Lit(Value::Float(-x)),
                e => Expr::Neg(Box::new(e)),
            });
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr> {
        let expr = match self.next() {
            Token::Int(i) => Expr::Lit(Value::Int(i)),
            Token::Float(x) => Expr::Lit(Value::Float(x)),
            Token::Str(s) => Expr::Lit(Value::Text(s)),
            Token::Keyword(Keyword::Null) => Expr::Lit(Value::Null),
            Token::Keyword(k @ (Keyword::True | Keyword::False)) => {
                Expr::Lit(Value::Bool(k == Keyword::True))
            }
            Token::Sym("(") => {
                let e = self.expr()?;
                self.expect_sym(")")?;
                e
            }
            Token::Ident(name) if self.eat_sym("(") => {
                let agg = match name.as_str() {
                    "count" => AggFn::Count,
                    "sum" => AggFn::Sum,
                    "avg" => AggFn::Avg,
                    "min" => AggFn::Min,
                    "max" => AggFn::Max,
                    _ => return Err(SqlError::Parse { expected: "function name".into(), found: name }),
                };
                let arg = if self.eat_sym("*") { None } else { Some(Box::new(self.expr()?)) };
                self.expect_sym(")")?;
                Expr::Agg(agg, arg)
            }
            Token::Ident(name) => {
                if self.eat_sym(".") {
                    Expr::Column { table: Some(name), name: self.ident()? }
                } else {
                    Expr::Column { table: None, name }
                }
            }
            other => {
                return Err(SqlError::Parse { expected: "expression".into(), found: format!("{other:?}") });
            }
        };
        Ok(expr)
    }
}

// ---------------------------------------------------------------------------
// Planning
// ---------------------------------------------------------------------------

type Row = Vec<Value>;

#[derive(Debug, Clone, Default)]
struct Schema {
    columns: Vec<(String, String)>,
}

impl Schema {
    fn of(alias: &str, columns: &[String]) -> Schema {
        Schema { columns: columns.iter().map(|c| (alias.to_owned(), c.clone())).collect() }
    }

    fn concat(&self, other: &Schema) -> Schema {
        Schema { columns: self.columns.iter().chain(&other.columns).cloned().collect() }
    }

    fn resolve(&self, table: Option<&str>, name: &str) -> Result<usize> {
        let mut hits = self
            .columns
            .iter()
            .enumerate()
            .filter(|(_, (t, c))| c == name && table.is_none_or(|want| want == t))
            .map(|(i, _)| i);
        match (hits.next(), hits.next()) {
            (Some(i), None) => Ok(i),
            (Some(_), Some(_)) => Err(SqlError::Ambiguous(name.to_string())),
            _ => Err(SqlError::UnknownColumn(match table {
                Some(t) => format!("{t}.{name}"),
                None => name.to_string(),
            })),
        }
    }
}

/// Replaces column names by positions.
fn bind(expr: &Expr, schema: &Schema) -> Result<Expr> {
    Ok(match expr {
        Expr::Column { table, name } => Expr::Slot(schema.resolve(table.as_deref(), name)?),
        Expr::Binary(op, l, r) => {
            Expr::Binary(*op, Box::new(bind(l, schema)?), Box::new(bind(r, schema)?))
        }
        Expr::Not(e) => Expr::Not(Box::new(bind(e, schema)?)),
        Expr::Neg(e) => Expr::Neg(Box::new(bind(e, schema)?)),
        Expr::IsNull { expr, negated } => {
            Expr::IsNull { expr: Box::new(bind(expr, schema)?), negated: *negated }
        }
        Expr::Agg(f, arg) => Expr::Agg(
            *f,
            match arg {
                Some(a) => Some(Box::new(bind(a, schema)?)),
                None => None,
            },
        ),
        Expr::Lit(_) | Expr::Slot(_) => expr.clone(),
    })
}

/// Evaluates what is known without a row.
fn fold(expr: Expr) -> Expr {
    match expr {
        Expr::Binary(op, l, r) => {
            let (l, r) = (fold(*l), fold(*r));
            if let (Expr::Lit(a), Expr::Lit(b)) = (&l, &r)
                && let Ok(v) = binary(op, a, b)
            {
                return Expr::Lit(v);
            }
            Expr::Binary(op, Box::new(l), Box::new(r))
        }
        Expr::Not(e) => Expr::Not(Box::new(fold(*e))),
        Expr::Neg(e) => Expr::Neg(Box::new(fold(*e))),
        other => other,
    }
}

fn split_and(expr: Expr, out: &mut Vec<Expr>) {
    match expr {
        Expr::Binary(BinOp::And, l, r) => {
            split_and(*l, out);
            split_and(*r, out);
        }
        e => out.push(e),
    }
}

fn max_slot(expr: &Expr) -> Option<usize> {
    match expr {
        Expr::Slot(i) => Some(*i),
        Expr::Binary(_, l, r) => max_slot(l).max(max_slot(r)),
        Expr::Not(e) | Expr::Neg(e) | Expr::IsNull { expr: e, .. } => max_slot(e),
        Expr::Agg(_, Some(e)) => max_slot(e),
        _ => None,
    }
}

fn collect_aggs(expr: &Expr, out: &mut Vec<Expr>) {
    match expr {
        Expr::Agg(..) => {
            if !out.contains(expr) {
                out.push(expr.clone());
            }
        }
        Expr::Binary(_, l, r) => {
            collect_aggs(l, out);
            collect_aggs(r, out);
        }
        Expr::Not(e) | Expr::Neg(e) | Expr::IsNull { expr: e, .. } => collect_aggs(e, out),
        _ => {}
    }
}

/// After grouping, rows are [keys.., aggregates..]; expressions are rewritten to that shape.
fn rewrite_grouped(expr: &Expr, keys: &[Expr], aggs: &[Expr]) -> Result<Expr> {
    if let Some(i) = keys.iter().position(|k| k == expr) {
        return Ok(Expr::Slot(i));
    }
    if let Some(i) = aggs.iter().position(|a| a == expr) {
        return Ok(Expr::Slot(keys.len() + i));
    }
    let go = |e: &Expr| rewrite_grouped(e, keys, aggs).map(Box::new);
    match expr {
        Expr::Lit(_) => Ok(expr.clone()),
        Expr::Binary(op, l, r) => Ok(Expr::Binary(*op, go(l)?, go(r)?)),
        Expr::Not(e) => Ok(Expr::Not(go(e)?)),
        Expr::Neg(e) => Ok(Expr::Neg(go(e)?)),
        Expr::IsNull { expr, negated } => Ok(Expr::IsNull { expr: go(expr)?, negated: *negated }),
        other => Err(SqlError::UnknownColumn(format!("{other} (not grouped)"))),
    }
}

#[derive(Debug)]
enum Plan {
    Scan { table: String, alias: String },
    Filter { input: Box<Plan>, pred: Expr },
    HashJoin { left: Box<Plan>, right: Box<Plan>, lkey: Expr, rkey: Expr },
    LoopJoin { left: Box<Plan>, right: Box<Plan>, pred: Expr },
    Group { input: Box<Plan>, keys: Vec<Expr>, aggs: Vec<Expr> },
    Project { input: Box<Plan>, exprs: Vec<Expr> },
    Sort { input: Box<Plan>, keys: Vec<(Expr, bool)> },
    Limit { input: Box<Plan>, count: usize },
    Single,
}

impl Plan {
    fn explain(&self, depth: usize, out: &mut String) {
        let pad = "  ".repeat(depth);
        let join = |v: &[Expr]| v.iter().map(|e| e.to_string()).collect::<Vec<_>>().join(", ");
        let (line, children): (String, Vec<&Plan>) = match self {
            Plan::Scan { table, alias } if table == alias => (format!("Scan {table}"), vec![]),
            Plan::Scan { table, alias } => (format!("Scan {table} as {alias}"), vec![]),
            Plan::Filter { input, pred } => (format!("Filter {pred}"), vec![input]),
            Plan::HashJoin { left, right, lkey, rkey } => {
                (format!("HashJoin {lkey} = {rkey}"), vec![left, right])
            }
            Plan::LoopJoin { left, right, pred } => (format!("LoopJoin {pred}"), vec![left, right]),
            Plan::Group { input, keys, aggs } => {
                (format!("Group [{}] [{}]", join(keys), join(aggs)), vec![input])
            }
            Plan::Project { input, exprs } => (format!("Project {}", join(exprs)), vec![input]),
            Plan::Sort { input, keys } => {
                let keys: Vec<String> = keys
                    .iter()
                    .map(|(e, desc)| format!("{e}{}", if *desc { " desc" } else { "" }))
                    .collect();
                (format!("Sort {}", keys.join(", ")), vec![input])
            }
            Plan::Limit { input, count } => (format!("Limit {count}"), vec![input]),
            Plan::Single => ("Single".to_string(), vec![]),
        };
        out.push_str(&format!("{pad}{line}\n"));
        for c in children {
            c.explain(depth + 1, out);
        }
    }
}

// ---------------------------------------------------------------------------
// Execution
// ---------------------------------------------------------------------------

fn binary(op: BinOp, a: &Value, b: &Value) -> Result<Value> {
    use BinOp::*;
    let mismatch =
        || SqlError::Type { op: op.symbol(), left: a.type_name(), right: b.type_name() };
    match op {
        And | Or => match (a, b) {
            (Value::Bool(x), Value::Bool(y)) => Ok(Value::Bool(if op == And { *x && *y } else { *x || *y })),
            (Value::Null, Value::Bool(k)) | (Value::Bool(k), Value::Null) => {
                Ok(if *k == (op == Or) { Value::Bool(*k) } else { Value::Null })
            }
            (Value::Null, Value::Null) => Ok(Value::Null),
            _ => Err(mismatch()),
        },
        _ if *a == Value::Null || *b == Value::Null => Ok(Value::Null),
        Eq | Ne | Lt | Le | Gt | Ge => {
            if a.rank() != b.rank() {
                return Err(mismatch());
            }
            let ord = a.total_cmp(b);
            Ok(Value::Bool(match op {
                Eq => ord.is_eq(),
                Ne => ord.is_ne(),
                Lt => ord.is_lt(),
                Le => ord.is_le(),
                Gt => ord.is_gt(),
                _ => ord.is_ge(),
            }))
        }
        _ => match (a, b) {
            (Value::Int(x), Value::Int(y)) => match op {
                Add => Ok(Value::Int(x.wrapping_add(*y))),
                Sub => Ok(Value::Int(x.wrapping_sub(*y))),
                Mul => Ok(Value::Int(x.wrapping_mul(*y))),
                Div => x.checked_div(*y).map(Value::Int).ok_or(SqlError::DivisionByZero),
                _ => x.checked_rem(*y).map(Value::Int).ok_or(SqlError::DivisionByZero),
            },
            (Value::Text(x), Value::Text(y)) if op == Add => Ok(Value::Text(format!("{x}{y}"))),
            _ => {
                let (x, y) = a.as_f64().zip(b.as_f64()).ok_or_else(mismatch)?;
                Ok(Value::Float(match op {
                    Add => x + y,
                    Sub => x - y,
                    Mul => x * y,
                    Div => x / y,
                    _ => x % y,
                }))
            }
        },
    }
}

fn eval(expr: &Expr, row: &[Value]) -> Result<Value> {
    match expr {
        Expr::Lit(v) => Ok(v.clone()),
        Expr::Slot(i) => Ok(row[*i].clone()),
        Expr::Binary(op, l, r) => binary(*op, &eval(l, row)?, &eval(r, row)?),
        Expr::Not(e) => match eval(e, row)? {
            Value::Bool(b) => Ok(Value::Bool(!b)),
            Value::Null => Ok(Value::Null),
            v => Err(SqlError::Type { op: "NOT", left: v.type_name(), right: "bool" }),
        },
        Expr::Neg(e) => binary(BinOp::Sub, &Value::Int(0), &eval(e, row)?),
        Expr::IsNull { expr, negated } => Ok(Value::Bool((eval(expr, row)? == Value::Null) != *negated)),
        Expr::Column { name, .. } => Err(SqlError::UnknownColumn(name.clone())),
        Expr::Agg(..) => Err(SqlError::UnknownColumn(expr.to_string())),
    }
}

fn is_true(v: &Value) -> bool {
    matches!(v, Value::Bool(true))
}

/// A pull-based operator.
trait Operator {
    fn next(&mut self) -> Result<Option<Row>>;
}

struct ScanOp<'a> {
    rows: std::slice::Iter<'a, Row>,
}

impl<'a> Operator for ScanOp<'a> {
    fn next(&mut self) -> Result<Option<Row>> {
        Ok(self.rows.next().cloned())
    }
}

struct FilterOp<'a> {
    input: Box<dyn Operator + 'a>,
    pred: &'a Expr,
}

impl Operator for FilterOp<'_> {
    fn next(&mut self) -> Result<Option<Row>> {
        while let Some(row) = self.input.next()? {
            if is_true(&eval(self.pred, &row)?) {
                return Ok(Some(row));
            }
        }
        Ok(None)
    }
}

struct ProjectOp<'a> {
    input: Box<dyn Operator + 'a>,
    exprs: &'a [Expr],
}

impl Operator for ProjectOp<'_> {
    fn next(&mut self) -> Result<Option<Row>> {
        match self.input.next()? {
            Some(row) => self.exprs.iter().map(|e| eval(e, &row)).collect::<Result<Row>>().map(Some),
            None => Ok(None),
        }
    }
}

struct HashJoinOp<'a> {
    left: Box<dyn Operator + 'a>,
    table: HashMap<String, Vec<Row>>,
    lkey: &'a Expr,
    pending: Vec<Row>,
}

impl Operator for HashJoinOp<'_> {
    fn next(&mut self) -> Result<Option<Row>> {
        loop {
            if let Some(row) = self.pending.pop() {
                return Ok(Some(row));
            }
            let Some(row) = self.left.next()? else { return Ok(None) };
            let key = eval(self.lkey, &row)?;
            if key == Value::Null {
                continue;
            }
            if let Some(matches) = self.table.get(&key.key()) {
                for m in matches.iter().rev() {
                    let mut joined = row.clone();
                    joined.extend(m.iter().cloned());
                    self.pending.push(joined);
                }
            }
        }
    }
}

struct LimitOp<'a> {
    input: Box<dyn Operator + 'a>,
    left: usize,
}

impl Operator for LimitOp<'_> {
    fn next(&mut self) -> Result<Option<Row>> {
        if self.left == 0 {
            return Ok(None);
        }
        self.left -= 1;
        self.input.next()
    }
}

struct Materialized {
    rows: std::vec::IntoIter<Row>,
}

impl Operator for Materialized {
    fn next(&mut self) -> Result<Option<Row>> {
        Ok(self.rows.next())
    }
}

fn drain(mut op: Box<dyn Operator + '_>) -> Result<Vec<Row>> {
    let mut rows = Vec::new();
    while let Some(r) = op.next()? {
        rows.push(r);
    }
    Ok(rows)
}

#[derive(Debug, Clone)]
struct Accumulator {
    func: AggFn,
    count: i64,
    sum: Value,
    best: Option<Value>,
}

impl Accumulator {
    fn new(func: AggFn) -> Self {
        Accumulator { func, count: 0, sum: Value::Int(0), best: None }
    }

    fn add(&mut self, v: Value) -> Result<()> {
        if v == Value::Null {
            return Ok(());
        }
        self.count += 1;
        match self.func {
            AggFn::Count => {}
            AggFn::Sum | AggFn::Avg => self.sum = binary(BinOp::Add, &self.sum, &v)?,
            AggFn::Min | AggFn::Max => {
                let want = if self.func == AggFn::Min { Ordering::Less } else { Ordering::Greater };
                match &self.best {
                    Some(b) if v.total_cmp(b) != want => {}
                    _ => self.best = Some(v),
                }
            }
        }
        Ok(())
    }

    fn finish(self) -> Value {
        match self.func {
            AggFn::Count => Value::Int(self.count),
            AggFn::Sum if self.count == 0 => Value::Null,
            AggFn::Sum => self.sum,
            AggFn::Avg => match self.sum.as_f64() {
                Some(s) if self.count > 0 => Value::Float(s / self.count as f64),
                _ => Value::Null,
            },
            AggFn::Min | AggFn::Max => self.best.unwrap_or(Value::Null),
        }
    }
}

#[derive(Debug, Default)]
struct Table {
    columns: Vec<String>,
    rows: Vec<Row>,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Changed(usize),
    Rows { header: Vec<String>, rows: Vec<Row> },
}

#[derive(Default)]
pub struct Database {
    tables: BTreeMap<String, Table>,
}

impl Database {
    pub fn new() -> Self {
        Self::default()
    }

    fn table(&self, name: &str) -> Result<&Table> {
        self.tables.get(name).ok_or_else(|| SqlError::UnknownTable(name.to_string()))
    }

    pub fn execute(&mut self, sql: &str) -> Result<Outcome> {
        match Parser::new(sql)?.statement()? {
            Statement::Create { table, columns } => {
                self.tables.insert(table, Table { columns, rows: Vec::new() });
                Ok(Outcome::Changed(0))
            }
            Statement::Insert { table, rows } => {
                let expected = self.table(&table)?.columns.len();
                let mut new_rows = Vec::with_capacity(rows.len());
                for r in &rows {
                    if r.len() != expected {
                        return Err(SqlError::Arity { table, expected, got: r.len() });
                    }
                    new_rows.push(r.iter().map(|e| eval(e, &[])).collect::<Result<Row>>()?);
                }
                let n = new_rows.len();
                self.tables.entry(table).or_default().rows.append(&mut new_rows);
                Ok(Outcome::Changed(n))
            }
            Statement::Update { table, sets, filter } => {
                let t = self.tables.get_mut(&table).ok_or(SqlError::UnknownTable(table.clone()))?;
                let schema = Schema::of(&table, &t.columns);
                let filter = filter.map(|f| bind(&f, &schema)).transpose()?;
                let mut bound = Vec::new();
                for (col, e) in &sets {
                    bound.push((schema.resolve(None, col)?, bind(e, &schema)?));
                }
                let mut changed = 0;
                for row in t.rows.iter_mut() {
                    if let Some(f) = &filter
                        && !is_true(&eval(f, row)?)
                    {
                        continue;
                    }
                    let values: Vec<Value> =
                        bound.iter().map(|(_, e)| eval(e, row)).collect::<Result<_>>()?;
                    for ((slot, _), v) in bound.iter().zip(values) {
                        row[*slot] = v;
                    }
                    changed += 1;
                }
                Ok(Outcome::Changed(changed))
            }
            Statement::Delete { table, filter } => {
                let t = self.tables.get_mut(&table).ok_or(SqlError::UnknownTable(table.clone()))?;
                let schema = Schema::of(&table, &t.columns);
                let filter = filter.map(|f| bind(&f, &schema)).transpose()?;
                let before = t.rows.len();
                let mut failure = None;
                t.rows.retain(|row| match &filter {
                    None => false,
                    Some(f) => match eval(f, row) {
                        Ok(v) => !is_true(&v),
                        Err(e) => {
                            failure.get_or_insert(e);
                            true
                        }
                    },
                });
                match failure {
                    Some(e) => Err(e),
                    None => Ok(Outcome::Changed(before - t.rows.len())),
                }
            }
            Statement::Select(sel) => {
                let (plan, header) = self.plan(&sel)?;
                let rows = drain(self.open(&plan)?)?;
                Ok(Outcome::Rows { header, rows })
            }
        }
    }

    pub fn explain(&self, sql: &str) -> Result<String> {
        match Parser::new(sql)?.statement()? {
            Statement::Select(sel) => {
                let mut out = String::new();
                self.plan(&sel)?.0.explain(0, &mut out);
                Ok(out)
            }
            _ => Err(SqlError::Parse { expected: "SELECT".into(), found: "other statement".into() }),
        }
    }

    fn plan(&self, sel: &Select) -> Result<(Plan, Vec<String>)> {
        let mut schema = Schema::default();
        let mut plan = Plan::Single;
        let mut conds: Vec<Expr> = Vec::new();
        if let Some(from) = &sel.from {
            schema = Schema::of(&from.alias, &self.table(&from.name)?.columns);
            plan = Plan::Scan { table: from.name.clone(), alias: from.alias.clone() };
        }
        // Conditions that need only the first table are applied before the joins.
        let full = sel.joins.iter().try_fold(schema.clone(), |acc, (t, _)| {
            Ok::<_, SqlError>(acc.concat(&Schema::of(&t.alias, &self.table(&t.name)?.columns)))
        })?;
        if let Some(f) = &sel.filter {
            split_and(fold(bind(f, &full)?), &mut conds);
        }
        let width = schema.columns.len();
        let (early, late): (Vec<Expr>, Vec<Expr>) =
            conds.into_iter().partition(|c| max_slot(c).is_none_or(|m| m < width));
        for pred in early {
            plan = Plan::Filter { input: Box::new(plan), pred };
        }
        for (t, cond) in &sel.joins {
            let right_schema = Schema::of(&t.alias, &self.table(&t.name)?.columns);
            let joined = schema.concat(&right_schema);
            let right = Box::new(Plan::Scan { table: t.name.clone(), alias: t.alias.clone() });
            let left = Box::new(plan);
            plan = match cond {
                Expr::Binary(BinOp::Eq, a, b) => {
                    let sides = match (bind(a, &schema), bind(b, &right_schema)) {
                        (Ok(l), Ok(r)) => Some((l, r)),
                        _ => match (bind(b, &schema), bind(a, &right_schema)) {
                            (Ok(l), Ok(r)) => Some((l, r)),
                            _ => None,
                        },
                    };
                    match sides {
                        Some((lkey, rkey)) => Plan::HashJoin { left, right, lkey, rkey },
                        None => Plan::LoopJoin { left, right, pred: bind(cond, &joined)? },
                    }
                }
                _ => Plan::LoopJoin { left, right, pred: bind(cond, &joined)? },
            };
            schema = joined;
        }
        for pred in late {
            plan = Plan::Filter { input: Box::new(plan), pred };
        }

        let mut header = Vec::new();
        let mut exprs = Vec::new();
        if sel.star {
            for (i, (_, c)) in schema.columns.iter().enumerate() {
                header.push(c.clone());
                exprs.push(Expr::Slot(i));
            }
        }
        for item in &sel.items {
            header.push(item.alias.clone().unwrap_or_else(|| item.expr.to_string()));
            exprs.push(fold(bind(&item.expr, &schema)?));
        }
        // ORDER BY may name an output alias.
        let mut order = Vec::new();
        for (e, desc) in &sel.order_by {
            let by_alias = match e {
                Expr::Column { table: None, name } => {
                    sel.items.iter().position(|it| it.alias.as_deref() == Some(name.as_str()))
                }
                _ => None,
            };
            let bound = match by_alias {
                Some(i) => exprs[i].clone(),
                None => bind(e, &schema)?,
            };
            order.push((bound, *desc));
        }
        let mut having = match &sel.having {
            Some(h) => Some(bind(h, &schema)?),
            None => None,
        };

        let mut aggs = Vec::new();
        exprs.iter().chain(order.iter().map(|(e, _)| e)).chain(&having).for_each(|e| collect_aggs(e, &mut aggs));
        if !aggs.is_empty() || !sel.group_by.is_empty() {
            let keys = sel.group_by.iter().map(|k| bind(k, &schema)).collect::<Result<Vec<_>>>()?;
            for e in exprs.iter_mut().chain(order.iter_mut().map(|(e, _)| e)).chain(having.iter_mut()) {
                *e = rewrite_grouped(e, &keys, &aggs)?;
            }
            plan = Plan::Group { input: Box::new(plan), keys, aggs };
        }
        if let Some(pred) = having {
            plan = Plan::Filter { input: Box::new(plan), pred };
        }
        if !order.is_empty() {
            plan = Plan::Sort { input: Box::new(plan), keys: order };
        }
        plan = Plan::Project { input: Box::new(plan), exprs };
        if let Some(count) = sel.limit {
            plan = Plan::Limit { input: Box::new(plan), count };
        }
        Ok((plan, header))
    }

    fn open<'a>(&'a self, plan: &'a Plan) -> Result<Box<dyn Operator + 'a>> {
        Ok(match plan {
            Plan::Single => Box::new(Materialized { rows: vec![Vec::new()].into_iter() }),
            Plan::Scan { table, .. } => Box::new(ScanOp { rows: self.table(table)?.rows.iter() }),
            Plan::Filter { input, pred } => Box::new(FilterOp { input: self.open(input)?, pred }),
            Plan::Project { input, exprs } => Box::new(ProjectOp { input: self.open(input)?, exprs }),
            Plan::Limit { input, count } => Box::new(LimitOp { input: self.open(input)?, left: *count }),
            Plan::HashJoin { left, right, lkey, rkey } => {
                let mut table: HashMap<String, Vec<Row>> = HashMap::new();
                let mut right = self.open(right)?;
                while let Some(row) = right.next()? {
                    let k = eval(rkey, &row)?;
                    if k != Value::Null {
                        table.entry(k.key()).or_default().push(row);
                    }
                }
                Box::new(HashJoinOp { left: self.open(left)?, table, lkey, pending: Vec::new() })
            }
            Plan::LoopJoin { left, right, pred } => {
                let right = drain(self.open(right)?)?;
                let mut out = Vec::new();
                for l in drain(self.open(left)?)? {
                    for r in &right {
                        let row: Row = l.iter().chain(r).cloned().collect();
                        if is_true(&eval(pred, &row)?) {
                            out.push(row);
                        }
                    }
                }
                Box::new(Materialized { rows: out.into_iter() })
            }
            Plan::Group { input, keys, aggs } => Box::new(Materialized {
                rows: self.group(input, keys, aggs)?.into_iter(),
            }),
            Plan::Sort { input, keys } => {
                let mut keyed = Vec::new();
                for row in drain(self.open(input)?)? {
                    let k = keys.iter().map(|(e, _)| eval(e, &row)).collect::<Result<Vec<_>>>()?;
                    keyed.push((k, row));
                }
                keyed.sort_by(|(a, _), (b, _)| {
                    a.iter()
                        .zip(b)
                        .zip(keys)
                        .map(|((x, y), (_, desc))| {
                            let o = x.total_cmp(y);
                            if *desc { o.reverse() } else { o }
                        })
                        .find(|o| o.is_ne())
                        .unwrap_or(Ordering::Equal)
                });
                let rows: Vec<Row> = keyed.into_iter().map(|(_, r)| r).collect();
                Box::new(Materialized { rows: rows.into_iter() })
            }
        })
    }

    fn group(&self, input: &Plan, keys: &[Expr], aggs: &[Expr]) -> Result<Vec<Row>> {
        let fresh = || -> Vec<Accumulator> {
            aggs.iter()
                .filter_map(|a| if let Expr::Agg(f, _) = a { Some(Accumulator::new(*f)) } else { None })
                .collect()
        };
        let mut order: Vec<(Row, Vec<Accumulator>)> = Vec::new();
        let mut index: HashMap<String, usize> = HashMap::new();
        if keys.is_empty() {
            order.push((Vec::new(), fresh()));
            index.insert(String::new(), 0);
        }
        let mut input = self.open(input)?;
        while let Some(row) = input.next()? {
            let key = keys.iter().map(|k| eval(k, &row)).collect::<Result<Row>>()?;
            let name = key.iter().map(Value::key).collect::<Vec<_>>().join("\u{1}");
            let at = *index.entry(name).or_insert_with(|| {
                order.push((key, fresh()));
                order.len() - 1
            });
            for (acc, agg) in order[at].1.iter_mut().zip(aggs) {
                let v = match agg {
                    Expr::Agg(_, Some(arg)) => eval(arg, &row)?,
                    _ => Value::Int(1),
                };
                acc.add(v)?;
            }
        }
        Ok(order
            .into_iter()
            .map(|(mut key, accs)| {
                key.extend(accs.into_iter().map(Accumulator::finish));
                key
            })
            .collect())
    }
}

fn render(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Changed(n) => format!("{n} row(s) changed\n"),
        Outcome::Rows { header, rows } => {
            let cells: Vec<Vec<String>> =
                rows.iter().map(|r| r.iter().map(|v| v.to_string()).collect()).collect();
            let widths: Vec<usize> = header
                .iter()
                .enumerate()
                .map(|(i, h)| cells.iter().map(|r| r[i].len()).chain([h.len()]).max().unwrap_or(0))
                .collect();
            let line = |cols: &[String]| -> String {
                let parts: Vec<String> =
                    cols.iter().zip(&widths).map(|(c, w)| format!("{c:<w$}", w = *w)).collect();
                format!("| {} |\n", parts.join(" | "))
            };
            let mut out = line(header);
            let rule: Vec<String> = widths.iter().map(|w| "-".repeat(*w)).collect();
            out += &line(&rule);
            for r in &cells {
                out += &line(r);
            }
            out
        }
    }
}

fn sample() -> Result<Database> {
    let mut db = Database::new();
    for sql in [
        "CREATE TABLE people (id, name, city, age)",
        "CREATE TABLE orders (id, person, item, price, qty)",
        "INSERT INTO people VALUES (1, 'Ada', 'London', 36), (2, 'Bo', 'Oslo', 29), \
         (3, 'Cy', 'Oslo', NULL), (4, 'Di', 'Rome', 51), (5, 'Ed', 'London', 19)",
        "INSERT INTO orders VALUES (10, 1, 'pen', 1.5, 10), (11, 1, 'ink', 7.25, 2), (12, 2, 'pen', 1.5, 3), \
         (13, 4, 'book', 20, 1), (14, 4, 'pen', 1.4, 100), (15, 9, 'lamp', 35.0, 1)",
    ] {
        db.execute(sql)?;
    }
    Ok(db)
}

fn heavy(n: usize) -> Result<String> {
    let mut db = Database::new();
    db.execute("CREATE TABLE facts (id, grp, val)")?;
    db.execute("CREATE TABLE dims (grp, label)")?;
    for g in 0..50 {
        db.execute(&format!("INSERT INTO dims VALUES ({g}, 'label{}')", g % 7))?;
    }
    let mut seed = 12345u64;
    for chunk in 0..n {
        let mut sql = String::from("INSERT INTO facts VALUES ");
        for i in 0..200 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            if i > 0 {
                sql.push(',');
            }
            sql += &format!("({}, {}, {})", chunk * 200 + i, (seed >> 40) % 50, (seed >> 33) % 1000);
        }
        db.execute(&sql)?;
    }
    db.execute("UPDATE facts SET val = val * 2 + 1 WHERE id % 3 = 0")?;
    let out = db.execute(
        "SELECT d.label, COUNT(*) AS n, SUM(f.val) AS total, MAX(f.val) FROM facts f JOIN dims d ON f.grp = d.grp \
         WHERE f.val > 100 GROUP BY d.label HAVING COUNT(*) > 1 ORDER BY total DESC, d.label LIMIT 5",
    )?;
    Ok(render(&out))
}

fn main() {
    let scale: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(2);
    let mut db = match sample() {
        Ok(db) => db,
        Err(e) => {
            eprintln!("setup failed: {e}");
            std::process::exit(2);
        }
    };
    let queries = [
        "SELECT * FROM people",
        "SELECT name, age + 1 AS next FROM people WHERE age > 20 AND NOT city = 'Rome' ORDER BY next DESC",
        "SELECT p.name, o.item, o.price * o.qty AS total FROM people p JOIN orders o ON o.person = p.id ORDER BY total DESC",
        "SELECT city, COUNT(*) AS n, AVG(age) FROM people GROUP BY city ORDER BY n DESC, city",
        "SELECT p.city, SUM(o.price * o.qty) AS revenue FROM people p JOIN orders o ON p.id = o.person \
         WHERE p.age > 20 GROUP BY p.city HAVING SUM(o.qty) > 5 ORDER BY revenue",
        "SELECT a.name, b.name FROM people a JOIN people b ON a.age < b.age LIMIT 4",
        "SELECT 1 + 2 * 3 AS x, 'a' + 'b' AS y",
        "UPDATE people SET age = 40, city = 'Paris' WHERE age IS NULL",
        "DELETE FROM orders WHERE item = 'pen' AND qty < 5",
        "SELECT COUNT(*), MIN(price), MAX(item) FROM orders",
        "SELECT name FROM people WHERE city + 1 = 2",
        "SELECT nope FROM people",
        "SELECT id FROM people p JOIN orders o ON p.id = o.person",
        "SELECT name FORM people",
        "SELECT 'open FROM people",
        "SELECT 1 / 0",
    ];
    for q in queries {
        println!("> {q}");
        match db.execute(q) {
            Ok(out) => print!("{}", render(&out)),
            Err(e) => println!("error: {e}"),
        }
    }
    match db.explain(
        "SELECT p.city, COUNT(*) FROM people p JOIN orders o ON p.id = o.person WHERE p.age > 10 + 10 AND o.qty > 1 GROUP BY p.city LIMIT 3",
    ) {
        Ok(text) => print!("{text}"),
        Err(e) => println!("error: {e}"),
    }
    match heavy(scale) {
        Ok(text) => print!("{text}"),
        Err(e) => println!("error: {e}"),
    }
}

fn rows(db: &mut Database, sql: &str) -> Vec<Row> {
    match db.execute(sql) {
        Ok(Outcome::Rows { rows, .. }) => rows,
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn precedence() {
    let mut db = Database::new();
    assert_eq!(rows(&mut db, "SELECT 1 + 2 * 3 - 4"), vec![vec![Value::Int(3)]]);
    assert_eq!(rows(&mut db, "SELECT (1 + 2) * 3 = 9"), vec![vec![Value::Bool(true)]]);
}

#[test]
fn null_logic() {
    let mut db = Database::new();
    assert_eq!(rows(&mut db, "SELECT NULL AND FALSE"), vec![vec![Value::Bool(false)]]);
    assert_eq!(rows(&mut db, "SELECT NULL OR FALSE"), vec![vec![Value::Null]]);
}

#[test]
fn join_and_group() -> std::result::Result<(), SqlError> {
    let mut db = sample()?;
    let r = rows(
        &mut db,
        "SELECT p.name, COUNT(*) FROM people p JOIN orders o ON p.id = o.person GROUP BY p.name ORDER BY p.name",
    );
    assert_eq!(r.len(), 3);
    assert_eq!(r[0], vec![Value::Text("Ada".into()), Value::Int(2)]);
    Ok(())
}

#[test]
fn errors() {
    let mut db = sample().unwrap();
    assert_eq!(db.execute("SELECT x FROM y"), Err(SqlError::UnknownTable("y".into())));
    assert_eq!(db.execute("SELECT 1 / 0"), Err(SqlError::DivisionByZero));
    assert!(matches!(db.execute("SELECT id FROM people p JOIN orders o ON p.id = o.id"), Err(SqlError::Ambiguous(_))));
}

#[test]
fn update_and_delete() {
    let mut db = sample().unwrap();
    assert_eq!(db.execute("UPDATE people SET age = 1 WHERE city = 'Oslo'"), Ok(Outcome::Changed(2)));
    assert_eq!(db.execute("DELETE FROM people WHERE age = 1"), Ok(Outcome::Changed(2)));
    assert_eq!(rows(&mut db, "SELECT COUNT(*) FROM people"), vec![vec![Value::Int(3)]]);
}

#[test]
fn explain_pushes_filter() {
    let db = sample().unwrap();
    let text = db.explain("SELECT p.name FROM people p JOIN orders o ON p.id = o.person WHERE p.age > 30").unwrap();
    assert!(text.contains("Filter (#3 > 30)"), "{text}");
    assert!(text.lines().last().unwrap().trim_start().starts_with("Scan orders"));
}
