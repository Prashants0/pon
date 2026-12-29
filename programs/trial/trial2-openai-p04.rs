use std::collections::BTreeMap;

type Address = &'static str;

enum Cell {
    Number(i64),
    Text(&'static str),
    Formula(Address, char, Address),
}

#[derive(Clone)]
enum Value {
    Number(i64),
    Text(&'static str),
}

type Evaluation = Result<Value, String>;

#[derive(Default)]
struct Sheet {
    cells: BTreeMap<Address, Cell>,
    cache: BTreeMap<Address, Evaluation>,
    path: Vec<Address>,
}

impl Sheet {
    fn evaluate(&mut self, addr: Address) -> Evaluation {
        if let Some(result) = self.cache.get(addr) {
            return result.clone();
        }
        if let Some(first) = self.path.iter().position(|&a| a == addr) {
            let cycle = self.path[first..].join(" -> ");
            return Err(format!("cycle {cycle} -> {addr}"));
        }
        self.path.push(addr);
        let result = match self.cells.get(addr) {
            Some(&Cell::Number(n)) => Ok(Value::Number(n)),
            Some(&Cell::Text(s)) => Ok(Value::Text(s)),
            Some(&Cell::Formula(a, op, b)) => self.calculate(a, op, b),
            None => Err(format!("missing {addr}")),
        };
        self.path.pop();
        self.cache.insert(addr, result.clone());
        result
    }

    fn calculate(&mut self, a: Address, op: char, b: Address) -> Evaluation {
        let left = self.evaluate(a)?;
        let right = self.evaluate(b)?;
        match (left, op, right) {
            (Value::Number(x), '+', Value::Number(y)) => Ok(Value::Number(x + y)),
            (Value::Number(x), '*', Value::Number(y)) => Ok(Value::Number(x * y)),
            _ => Err(format!("invalid operands for {op}")),
        }
    }
}

fn main() {
    use Cell::*;
    let mut sheet = Sheet {
        cells: BTreeMap::from([
            ("A1", Text("Paint")),
            ("A2", Number(12)),
            ("A3", Number(7)),
            ("B1", Formula("A2", '*', "A3")),
            ("B2", Formula("B1", '+', "A3")),
            ("B3", Formula("A1", '+', "A2")),
            ("C1", Formula("C2", '+', "A2")),
            ("C2", Formula("C1", '*', "A3")),
            ("C3", Formula("C3", '+', "B1")),
            ("D1", Formula("B2", '+', "D2")),
        ]),
        ..Sheet::default()
    };
    for addr in sheet.cells.keys().copied().collect::<Vec<_>>() {
        let display = match sheet.evaluate(addr) {
            Ok(Value::Number(n)) => n.to_string(),
            Ok(Value::Text(s)) => s.to_owned(),
            Err(error) => format!("#{error}"),
        };
        println!("{addr}  {display}");
    }
    assert!(matches!(sheet.evaluate("B2"), Ok(Value::Number(91))));
}
