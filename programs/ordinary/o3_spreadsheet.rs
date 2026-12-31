//! A spreadsheet: formulas with cell references, ranges and functions, recalculated in
//! dependency order, with errors for cycles and bad references that spread to dependents.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct CellRef {
    row: u32,
    col: u32,
}

impl CellRef {
    fn parse(text: &str) -> Option<CellRef> {
        let letters = text.bytes().take_while(u8::is_ascii_uppercase).count();
        if letters == 0 || letters > 2 || letters == text.len() {
            return None;
        }
        let col = text[..letters].bytes().fold(0, |acc, b| acc * 26 + u32::from(b - b'A') + 1) - 1;
        let row: u32 = text[letters..].parse().ok().filter(|&r| r >= 1)?;
        Some(CellRef { row: row - 1, col })
    }
}

impl fmt::Display for CellRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut letters = String::new();
        let mut col = self.col + 1;
        while col > 0 {
            letters.insert(0, (b'A' + ((col - 1) % 26) as u8) as char);
            col = (col - 1) / 26;
        }
        write!(f, "{letters}{}", self.row + 1)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Expr {
    Number(f64),
    Cell(CellRef),
    Range(CellRef, CellRef),
    Unary(Box<Expr>),
    Binary(Box<Expr>, char, Box<Expr>),
    Call(String, Vec<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
enum CellError {
    Parse(String),
    DivZero,
    Cycle,
    /// The error came from another cell.
    Ref(CellRef),
    Name(String),
    Value(&'static str),
}

impl fmt::Display for CellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CellError::Parse(_) => f.write_str("#PARSE!"),
            CellError::DivZero => f.write_str("#DIV/0!"),
            CellError::Cycle => f.write_str("#CYCLE!"),
            CellError::Ref(_) => f.write_str("#REF!"),
            CellError::Name(_) => f.write_str("#NAME?"),
            CellError::Value(_) => f.write_str("#VALUE!"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Empty,
    Number(f64),
    Text(String),
    Error(CellError),
}

struct Parser<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

type ParseResult = Result<Expr, String>;

impl<'a> Parser<'a> {
    fn skip_spaces(&mut self) {
        while self.chars.next_if(|c| c.is_whitespace()).is_some() {}
    }

    fn eat(&mut self, wanted: char) -> bool {
        self.skip_spaces();
        self.chars.next_if_eq(&wanted).is_some()
    }

    fn expression(&mut self) -> ParseResult {
        let mut left = self.term()?;
        loop {
            let op = if self.eat('+') { '+' } else if self.eat('-') { '-' } else { return Ok(left) };
            left = Expr::Binary(Box::new(left), op, Box::new(self.term()?));
        }
    }

    fn term(&mut self) -> ParseResult {
        let mut left = self.factor()?;
        loop {
            let op = if self.eat('*') { '*' } else if self.eat('/') { '/' } else { return Ok(left) };
            left = Expr::Binary(Box::new(left), op, Box::new(self.factor()?));
        }
    }

    fn factor(&mut self) -> ParseResult {
        let base = self.unary()?;
        if self.eat('^') {
            // Right associative.
            return Ok(Expr::Binary(Box::new(base), '^', Box::new(self.factor()?)));
        }
        Ok(base)
    }

    fn unary(&mut self) -> ParseResult {
        if self.eat('-') {
            return Ok(Expr::Unary(Box::new(self.unary()?)));
        }
        self.atom()
    }

    fn word(&mut self, accept: impl Fn(char) -> bool) -> String {
        let mut word = String::new();
        while let Some(c) = self.chars.next_if(|&c| accept(c)) {
            word.push(c);
        }
        word
    }

    fn atom(&mut self) -> ParseResult {
        self.skip_spaces();
        match self.chars.peek().copied() {
            Some('(') => {
                self.chars.next();
                let inner = self.expression()?;
                if !self.eat(')') {
                    return Err("missing `)`".to_string());
                }
                Ok(inner)
            }
            Some(c) if c.is_ascii_digit() || c == '.' => {
                let text = self.word(|c| c.is_ascii_digit() || c == '.');
                text.parse().map(Expr::Number).map_err(|_| format!("bad number `{text}`"))
            }
            Some(c) if c.is_ascii_alphabetic() => {
                let name = self.word(|c| c.is_ascii_alphanumeric()).to_ascii_uppercase();
                if self.eat('(') {
                    let mut args = Vec::new();
                    if !self.eat(')') {
                        loop {
                            args.push(self.expression()?);
                            if self.eat(')') {
                                break;
                            }
                            if !self.eat(',') {
                                return Err(format!("expected `,` or `)` in the arguments of {name}"));
                            }
                        }
                    }
                    return Ok(Expr::Call(name, args));
                }
                let first = CellRef::parse(&name).ok_or_else(|| format!("`{name}` is not a cell"))?;
                if self.eat(':') {
                    let second = self.word(|c| c.is_ascii_alphanumeric()).to_ascii_uppercase();
                    let second = CellRef::parse(&second).ok_or_else(|| format!("`{second}` is not a cell"))?;
                    return Ok(Expr::Range(first, second));
                }
                Ok(Expr::Cell(first))
            }
            Some(other) => Err(format!("unexpected `{other}`")),
            None => Err("the formula ends too early".to_string()),
        }
    }
}

fn parse_formula(text: &str) -> ParseResult {
    let mut parser = Parser { chars: text.chars().peekable() };
    let expr = parser.expression()?;
    parser.skip_spaces();
    match parser.chars.next() {
        None => Ok(expr),
        Some(extra) => Err(format!("unexpected `{extra}` after the formula")),
    }
}

fn range_cells(a: CellRef, b: CellRef) -> impl Iterator<Item = CellRef> {
    let (rows, cols) = (a.row.min(b.row)..=a.row.max(b.row), a.col.min(b.col)..=a.col.max(b.col));
    rows.flat_map(move |row| cols.clone().map(move |col| CellRef { row, col }))
}

fn references(expr: &Expr, out: &mut BTreeSet<CellRef>) {
    match expr {
        Expr::Number(_) => {}
        Expr::Cell(cell) => {
            out.insert(*cell);
        }
        Expr::Range(a, b) => out.extend(range_cells(*a, *b)),
        Expr::Unary(inner) => references(inner, out),
        Expr::Binary(left, _, right) => {
            references(left, out);
            references(right, out);
        }
        Expr::Call(_, args) => args.iter().for_each(|a| references(a, out)),
    }
}

enum Content {
    Text(String),
    Number(f64),
    Formula(Result<Expr, String>),
}

#[derive(Default)]
struct Sheet {
    cells: BTreeMap<CellRef, (String, Content)>,
    values: HashMap<CellRef, Value>,
    evaluations: usize,
}

impl Sheet {
    fn set(&mut self, cell: &str, input: &str) {
        let at = CellRef::parse(cell).unwrap_or_else(|| panic!("{cell} is not a cell name"));
        let content = match input.strip_prefix('=') {
            Some(formula) => Content::Formula(parse_formula(formula)),
            None => input.trim().parse().map(Content::Number).unwrap_or_else(|_| Content::Text(input.to_string())),
        };
        self.cells.insert(at, (input.to_string(), content));
    }

    fn number_of(&self, cell: CellRef) -> Result<Option<f64>, CellError> {
        match self.values.get(&cell) {
            None | Some(Value::Empty) => Ok(None),
            Some(Value::Number(n)) => Ok(Some(*n)),
            Some(Value::Text(_)) => Err(CellError::Value("text where a number is needed")),
            Some(Value::Error(_)) => Err(CellError::Ref(cell)),
        }
    }

    /// The numbers an argument stands for; ranges skip empty cells and text.
    fn numbers(&self, arg: &Expr) -> Result<Vec<f64>, CellError> {
        match arg {
            Expr::Range(a, b) => {
                let mut out = Vec::new();
                for cell in range_cells(*a, *b) {
                    match self.values.get(&cell) {
                        Some(Value::Number(n)) => out.push(*n),
                        Some(Value::Error(_)) => return Err(CellError::Ref(cell)),
                        _ => {}
                    }
                }
                Ok(out)
            }
            other => Ok(vec![self.eval(other)?]),
        }
    }

    fn eval(&self, expr: &Expr) -> Result<f64, CellError> {
        Ok(match expr {
            Expr::Number(n) => *n,
            Expr::Cell(cell) => self.number_of(*cell)?.unwrap_or(0.0),
            Expr::Range(..) => return Err(CellError::Value("a range where one value is needed")),
            Expr::Unary(inner) => -self.eval(inner)?,
            Expr::Binary(left, op, right) => {
                let (a, b) = (self.eval(left)?, self.eval(right)?);
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '/' if b == 0.0 => return Err(CellError::DivZero),
                    '/' => a / b,
                    '^' => a.powf(b),
                    _ => unreachable!("the parser only makes these operators"),
                }
            }
            Expr::Call(name, args) => {
                let mut all = Vec::new();
                for arg in args {
                    all.extend(self.numbers(arg)?);
                }
                match (name.as_str(), all.as_slice()) {
                    ("SUM", values) => values.iter().sum(),
                    ("COUNT", values) => values.len() as f64,
                    ("AVG", []) | ("MIN", []) | ("MAX", []) => return Err(CellError::DivZero),
                    ("AVG", values) => values.iter().sum::<f64>() / values.len() as f64,
                    ("MIN", values) => values.iter().copied().fold(f64::INFINITY, f64::min),
                    ("MAX", values) => values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                    ("ABS", [x]) => x.abs(),
                    ("SQRT", [x]) if *x < 0.0 => return Err(CellError::Value("square root of a negative number")),
                    ("SQRT", [x]) => x.sqrt(),
                    ("ROUND", [x, digits]) => {
                        let scale = 10f64.powi(*digits as i32);
                        (x * scale).round() / scale
                    }
                    ("IF", [condition, then, otherwise]) => if *condition != 0.0 { *then } else { *otherwise },
                    ("ABS" | "SQRT" | "ROUND" | "IF", _) => return Err(CellError::Value("wrong number of arguments")),
                    _ => return Err(CellError::Name(name.clone())),
                }
            }
        })
    }

    /// Recalculates everything in dependency order (Kahn's algorithm); what is left over is on a cycle.
    fn recalculate(&mut self) {
        self.values.clear();
        let mut depends_on: BTreeMap<CellRef, BTreeSet<CellRef>> = BTreeMap::new();
        for (&at, (_, content)) in &self.cells {
            let mut refs = BTreeSet::new();
            if let Content::Formula(Ok(expr)) = content {
                references(expr, &mut refs);
            }
            refs.retain(|r| self.cells.contains_key(r));
            depends_on.insert(at, refs);
        }
        let mut dependents: BTreeMap<CellRef, Vec<CellRef>> = BTreeMap::new();
        for (&at, refs) in &depends_on {
            for &r in refs {
                dependents.entry(r).or_default().push(at);
            }
        }
        let mut waiting: BTreeMap<CellRef, usize> = depends_on.iter().map(|(&at, refs)| (at, refs.len())).collect();
        let mut ready: Vec<CellRef> = waiting.iter().filter(|(_, n)| **n == 0).map(|(&at, _)| at).collect();
        ready.reverse();
        while let Some(at) = ready.pop() {
            waiting.remove(&at);
            self.evaluations += 1;
            let value = match &self.cells[&at].1 {
                Content::Text(text) if text.is_empty() => Value::Empty,
                Content::Text(text) => Value::Text(text.clone()),
                Content::Number(n) => Value::Number(*n),
                Content::Formula(Err(message)) => Value::Error(CellError::Parse(message.clone())),
                Content::Formula(Ok(expr)) => self.eval(expr).map_or_else(Value::Error, Value::Number),
            };
            self.values.insert(at, value);
            for &dependent in dependents.get(&at).into_iter().flatten() {
                let left = waiting.get_mut(&dependent).unwrap();
                *left -= 1;
                if *left == 0 {
                    ready.push(dependent);
                }
            }
        }
        for at in waiting.into_keys() {
            self.values.insert(at, Value::Error(CellError::Cycle));
        }
    }

    fn show(&self, cell: CellRef) -> String {
        match self.values.get(&cell) {
            None | Some(Value::Empty) => String::new(),
            Some(Value::Number(n)) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{n:.0}"),
            Some(Value::Number(n)) => format!("{n:.2}"),
            Some(Value::Text(text)) => text.clone(),
            Some(Value::Error(e)) => e.to_string(),
        }
    }

    fn print(&self) {
        let rows = self.cells.keys().map(|c| c.row).max().map_or(0, |r| r + 1);
        let cols = self.cells.keys().map(|c| c.col).max().map_or(0, |c| c + 1);
        let widths: Vec<usize> = (0..cols).map(|col| (0..rows).map(|row| self.show(CellRef { row, col }).chars().count()).max().unwrap_or(0).max(3)).collect();
        let header: Vec<String> = (0..cols).map(|col| format!("{:^w$}", CellRef { row: 0, col }.to_string().trim_end_matches('1'), w = widths[col as usize])).collect();
        println!("    | {}", header.join(" | "));
        for row in 0..rows {
            let line: Vec<String> = (0..cols)
                .map(|col| {
                    let at = CellRef { row, col };
                    let w = widths[col as usize];
                    match self.values.get(&at) {
                        Some(Value::Text(_)) => format!("{:<w$}", self.show(at)),
                        _ => format!("{:>w$}", self.show(at)),
                    }
                })
                .collect();
            println!("{:>3} | {}", row + 1, line.join(" | ").trim_end());
        }
    }
}

fn main() {
    let mut sheet = Sheet::default();
    let rows = [("Paper", "12", "4.5"), ("Pens", "40", "0.89"), ("Stapler", "2", "13.25"), ("Ink", "3", "19.99")];
    for (cell, title) in ["A1", "B1", "C1", "D1"].iter().zip(["item", "qty", "price", "total"]) {
        sheet.set(cell, title);
    }
    for (i, (item, quantity, price)) in rows.iter().enumerate() {
        let row = i + 2;
        sheet.set(&format!("A{row}"), item);
        sheet.set(&format!("B{row}"), quantity);
        sheet.set(&format!("C{row}"), price);
        sheet.set(&format!("D{row}"), &format!("=B{row}*C{row}"));
    }
    sheet.set("A7", "sum");
    sheet.set("B7", "=SUM(B2:B5)");
    sheet.set("D7", "=sum(D2:D5)");
    sheet.set("A8", "tax 19%");
    sheet.set("D8", "=ROUND(D7 * 0.19, 2)");
    sheet.set("A9", "total");
    sheet.set("D9", "=D7 + D8");
    sheet.set("A10", "average price");
    sheet.set("C10", "=AVG(C2:C5)");
    sheet.set("A11", "dearest / cheapest");
    sheet.set("C11", "=MAX(C2:C5) / MIN(C2:C5)");
    sheet.set("A12", "big order?");
    sheet.set("D12", "=IF(D9 - 200, 1, 0) * COUNT(A1:D5) + -2^2^3 / (1 + 1)");
    sheet.recalculate();
    sheet.print();
    println!("{} cells, {} evaluations", sheet.cells.len(), sheet.evaluations);

    sheet.set("B3", "400");
    sheet.set("C5", "=C4 * 1.5");
    sheet.recalculate();
    println!("after changing B3 and C5: D9 = {}, C10 = {}", sheet.show(CellRef::parse("D9").unwrap()), sheet.show(CellRef::parse("C10").unwrap()));

    let mut errors = Sheet::default();
    let inputs = [
        ("A1", "=B1 + 1"), ("B1", "=C1 * 2"), ("C1", "=A1"), ("D1", "=A1 + 5"),
        ("A2", "=1 / (3 - 3)"), ("B2", "=A2 + 1"), ("C2", "=SUM(A2:B2, 4)"), ("D2", "=NOPE(1)"),
        ("A3", "=2 +"), ("B3", "=(1 + 2"), ("C3", "=A3"), ("D3", "=3 $ 4"),
        ("A4", "hello"), ("B4", "=A4 * 2"), ("C4", "=SUM(A4:B5)"), ("D4", "=SQRT(0 - 4)"),
        ("A5", "=Z99 + 1"), ("B5", "=A1:A3"), ("C5", "=IF(1)"), ("D5", "=A5 ^ 0.5"),
        ("A6", "=AVG(Z1:Z9)"), ("B6", "=AB12"), ("C6", "=ABC1"), ("D6", "=A0"),
    ];
    for (cell, input) in inputs {
        errors.set(cell, input);
    }
    errors.recalculate();
    errors.print();
    for (at, value) in errors.values.iter().filter(|(_, v)| matches!(v, Value::Error(CellError::Parse(_) | CellError::Name(_) | CellError::Value(_)))).collect::<BTreeMap<_, _>>() {
        println!("{at}: {} -> {value:?}", errors.cells[at].0);
    }
    for name in ["A1", "Z9", "AA10", "ZZ1", "a1", "A", "7", "A01", "AAA1"] {
        println!("{name}: {:?}", CellRef::parse(name).map(|c| (c.row, c.col, c.to_string())));
    }
}
