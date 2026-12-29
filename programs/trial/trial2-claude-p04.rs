//! A miniature spreadsheet with formulas, cell references and circle detection.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Empty,
    Number(f64),
    Text(String),
}

#[derive(Debug, Clone, PartialEq)]
enum CellError {
    Circle(Vec<String>),
    DivideByZero,
    NotANumber(String),
    Syntax(String),
}

impl fmt::Display for CellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CellError::Circle(path) => write!(f, "#CIRCLE {}", path.join(" > ")),
            CellError::DivideByZero => write!(f, "#DIV/0"),
            CellError::NotANumber(cell) => write!(f, "#VALUE {cell} is text"),
            CellError::Syntax(rest) => write!(f, "#SYNTAX before '{rest}'"),
        }
    }
}

type Outcome = Result<Value, CellError>;

fn show(outcome: &Outcome) -> String {
    match outcome {
        Ok(Value::Empty) => String::new(),
        Ok(Value::Number(n)) => format!("{n:.2}"),
        Ok(Value::Text(text)) => text.clone(),
        Err(error) => error.to_string(),
    }
}

struct Sheet {
    cells: BTreeMap<&'static str, &'static str>,
}

impl Sheet {
    fn evaluate_all(&self) -> BTreeMap<&'static str, Outcome> {
        let mut evaluator = Evaluator { sheet: self, done: HashMap::new(), active: Vec::new() };
        self.cells.keys().map(|&name| (name, evaluator.cell(name))).collect()
    }
}

struct Evaluator<'a> {
    sheet: &'a Sheet,
    done: HashMap<String, Outcome>,
    /// The cells being worked out right now, outermost first.
    active: Vec<String>,
}

impl Evaluator<'_> {
    fn cell(&mut self, name: &str) -> Outcome {
        if let Some(outcome) = self.done.get(name) {
            return outcome.clone();
        }
        if let Some(start) = self.active.iter().position(|cell| cell == name) {
            let mut path = self.active[start..].to_vec();
            path.push(name.to_string());
            return Err(CellError::Circle(path));
        }
        let outcome = match self.sheet.cells.get(name) {
            None => Ok(Value::Empty),
            Some(content) => match content.strip_prefix('=') {
                Some(formula) => {
                    self.active.push(name.to_string());
                    let result = self.formula(formula);
                    self.active.pop();
                    result.map(Value::Number)
                }
                None => Ok(content.parse().map_or_else(|_| Value::Text(content.to_string()), Value::Number)),
            },
        };
        self.done.insert(name.to_string(), outcome.clone());
        outcome
    }

    fn formula(&mut self, source: &str) -> Result<f64, CellError> {
        let mut rest = source;
        let result = self.sum(&mut rest)?;
        if rest.is_empty() { Ok(result) } else { Err(CellError::Syntax(rest.to_string())) }
    }

    fn sum(&mut self, rest: &mut &str) -> Result<f64, CellError> {
        let mut total = self.product(rest)?;
        while let Some(op) = eat(rest, &['+', '-']) {
            let right = self.product(rest)?;
            total += if op == '+' { right } else { -right };
        }
        Ok(total)
    }

    fn product(&mut self, rest: &mut &str) -> Result<f64, CellError> {
        let mut total = self.atom(rest)?;
        while let Some(op) = eat(rest, &['*', '/']) {
            match (op, self.atom(rest)?) {
                ('*', right) => total *= right,
                (_, 0.0) => return Err(CellError::DivideByZero),
                (_, right) => total /= right,
            }
        }
        Ok(total)
    }

    fn atom(&mut self, rest: &mut &str) -> Result<f64, CellError> {
        if eat(rest, &['-']).is_some() {
            return Ok(-self.atom(rest)?);
        }
        if eat(rest, &['(']).is_some() {
            let inner = self.sum(rest)?;
            return eat(rest, &[')']).map(|_| inner).ok_or_else(|| CellError::Syntax(rest.to_string()));
        }
        let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '.').unwrap_or(rest.len());
        let (word, tail) = rest.split_at(end);
        let number = word.parse().map_err(|_| CellError::Syntax(rest.to_string()));
        *rest = tail;
        if !word.starts_with(|c: char| c.is_ascii_alphabetic()) {
            return number;
        }
        match self.cell(word)? {
            Value::Empty => Ok(0.0),
            Value::Number(n) => Ok(n),
            Value::Text(_) => Err(CellError::NotANumber(word.to_string())),
        }
    }
}

/// Removes one of the wanted symbols, and the spaces around it, from the front of `rest`.
fn eat(rest: &mut &str, wanted: &[char]) -> Option<char> {
    *rest = rest.trim_start();
    let symbol = rest.chars().next().filter(|c| wanted.contains(c))?;
    *rest = rest[symbol.len_utf8()..].trim_start();
    Some(symbol)
}

fn main() {
    let mut sheet = Sheet {
        cells: BTreeMap::from([
            ("A1", "Tea"), ("B1", "3.25"), ("C1", "4"), ("D1", "=B1*C1"),
            ("A2", "Bread"), ("B2", "2.8"), ("C2", "2"), ("D2", "=B2 * C2"),
            ("A3", "Cheese"), ("B3", "=(B1+B2)*2"), ("C3", "1"), ("D3", "=B3*C3"),
            ("A4", "Total"), ("D4", "=D1+D2+D3"), ("D5", "=D4*19/100"), ("D6", "=D4 - -D5"),
            ("E1", "=E2+1"), ("E2", "=E3*2"), ("E3", "=E1-D2"), ("E4", "=E4"),
            ("F1", "=D6/C9"), ("F2", "=A2+1"), ("F3", "=(1+2"), ("F4", "=2*/3"),
        ]),
    };
    let before = sheet.evaluate_all();
    for (name, outcome) in &before {
        println!("{name}  {:<11} {}", sheet.cells[name], show(outcome));
    }

    println!("After C1 = 10 and E3 = 5:");
    sheet.cells.extend([("C1", "10"), ("E3", "5")]);
    for (name, outcome) in sheet.evaluate_all() {
        if outcome != before[name] {
            println!("{name}  {} -> {}", show(&before[name]), show(&outcome));
        }
    }
}
