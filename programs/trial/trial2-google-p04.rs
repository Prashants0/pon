use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone)]
enum Cell { Num(f64), Text(&'static str), Formula(&'static str) }

#[derive(Clone)]
enum Val { Num(f64), Text(String) }

#[derive(Clone)]
enum EvalErr { Cycle(Vec<String>), Invalid(String) }

impl fmt::Display for EvalErr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EvalErr::Cycle(path) => write!(f, "CYCLE({})", path.join(" -> ")),
            EvalErr::Invalid(msg) => write!(f, "ERR({msg})"),
        }
    }
}

struct Sheet {
    cells: BTreeMap<String, Cell>,
    cache: BTreeMap<String, Val>,
}

impl Sheet {
    fn new(entries: &[(&str, Cell)]) -> Self {
        let cells = entries.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect();
        Self { cells, cache: BTreeMap::new() }
    }

    fn eval(&mut self, id: &str, stack: &mut Vec<String>) -> Result<Val, EvalErr> {
        if let Some(val) = self.cache.get(id) {
            return Ok(val.clone());
        }
        if let Some(pos) = stack.iter().position(|s| s == id) {
            let mut cycle = stack[pos..].to_vec();
            cycle.push(id.to_string());
            return Err(EvalErr::Cycle(cycle));
        }
        let cell = self.cells.get(id).cloned().ok_or_else(|| EvalErr::Invalid(format!("missing {id}")))?;
        stack.push(id.to_string());
        let res = match cell {
            Cell::Num(n) => Ok(Val::Num(n)),
            Cell::Text(s) => Ok(Val::Text(s.to_string())),
            Cell::Formula(expr) => self.eval_expr(expr, stack).map(Val::Num),
        };
        stack.pop();
        if let Ok(ref v) = res {
            self.cache.insert(id.to_string(), v.clone());
        }
        res
    }

    fn eval_num(&mut self, id: &str, stack: &mut Vec<String>) -> Result<f64, EvalErr> {
        match self.eval(id, stack)? {
            Val::Num(n) => Ok(n),
            Val::Text(_) => Err(EvalErr::Invalid(format!("{id} is text"))),
        }
    }

    fn eval_expr(&mut self, expr: &str, stack: &mut Vec<String>) -> Result<f64, EvalErr> {
        let expr = expr.trim();
        for ops in [(&['+', '-'][..]), (&['*', '/'][..])] {
            let mut depth = 0usize;
            for (i, ch) in expr.char_indices().rev() {
                match ch {
                    ')' => depth += 1,
                    '(' => depth = depth.saturating_sub(1),
                    _ if depth == 0 && i > 0 && ops.contains(&ch) => {
                        let lhs = self.eval_expr(&expr[..i], stack)?;
                        let rhs = self.eval_expr(&expr[i + 1..], stack)?;
                        return match ch {
                            '+' => Ok(lhs + rhs),
                            '-' => Ok(lhs - rhs),
                            '*' => Ok(lhs * rhs),
                            '/' if rhs != 0.0 => Ok(lhs / rhs),
                            _ => Err(EvalErr::Invalid("div by zero".into())),
                        };
                    }
                    _ => {}
                }
            }
        }
        if let Some(inner) = expr.strip_prefix("SUM(").and_then(|s| s.strip_suffix(')')) {
            let (a, b) = inner.split_once(':').ok_or_else(|| EvalErr::Invalid("bad range".into()))?;
            let ((c1, r1), (c2, r2)) = (parse_ref(a)?, parse_ref(b)?);
            let mut sum = 0.0;
            for c in c1..=c2 {
                for r in r1..=r2 {
                    sum += self.eval_num(&format!("{}{}", c as char, r), stack)?;
                }
            }
            return Ok(sum);
        }
        if let Ok(n) = expr.parse::<f64>() {
            Ok(n)
        } else {
            self.eval_num(expr, stack)
        }
    }
}

fn parse_ref(s: &str) -> Result<(u8, u32), EvalErr> {
    let b = s.trim().as_bytes();
    if b.len() < 2 || !b[0].is_ascii_uppercase() {
        return Err(EvalErr::Invalid(format!("bad ref {s}")));
    }
    let row = s.trim()[1..].parse().map_err(|_| EvalErr::Invalid(format!("bad row {s}")))?;
    Ok((b[0], row))
}

fn main() {
    let mut sheet = Sheet::new(&[
        ("A1", Cell::Text("Widget")),   ("B1", Cell::Num(12.50)), ("C1", Cell::Num(4.0)),
        ("D1", Cell::Formula("B1 * C1")),
        ("A2", Cell::Text("Gadget")),   ("B2", Cell::Num(29.00)), ("C2", Cell::Num(3.0)),
        ("D2", Cell::Formula("B2 * C2")),
        ("A3", Cell::Text("Subtotal")), ("D3", Cell::Formula("SUM(D1:D2)")),
        ("A4", Cell::Text("Tax 8%")),   ("D4", Cell::Formula("D3 * 0.08")),
        ("A5", Cell::Text("Total")),    ("D5", Cell::Formula("D3 + D4")),
        ("E1", Cell::Formula("E2 + 1")),
        ("E2", Cell::Formula("E3 * 2")),
        ("E3", Cell::Formula("E1 - 5")),
    ]);

    let keys: Vec<String> = sheet.cells.keys().cloned().collect();
    let mut cycle_count = 0;
    println!("=== Spreadsheet Evaluation ===");
    for k in keys {
        let mut stack = Vec::new();
        match sheet.eval(&k, &mut stack) {
            Ok(Val::Num(n)) => println!("  {k:<4} = {n:.2}"),
            Ok(Val::Text(t)) => println!("  {k:<4} = \"{t}\""),
            Err(e) => {
                if matches!(e, EvalErr::Cycle(_)) { cycle_count += 1; }
                println!("  {k:<4} = {e}");
            }
        }
    }
    println!("Found {cycle_count} cell(s) participating in reference cycles.");
}
