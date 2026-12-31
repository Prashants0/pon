//! A tiny SQL-like query engine over tables in memory:
//! SELECT cols FROM t [WHERE cond] [GROUP BY col] [ORDER BY col [DESC]] [LIMIT n].
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
enum Datum {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
}

impl fmt::Display for Datum {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Datum::Null => f.pad("NULL"),
            Datum::Int(i) => f.pad(&i.to_string()),
            Datum::Real(r) => f.pad(&format!("{r:.2}")),
            Datum::Text(t) => f.pad(t),
        }
    }
}

impl PartialOrd for Datum {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        use Datum::*;
        match (self, other) {
            (Null, Null) => Some(Ordering::Equal),
            (Null, _) => Some(Ordering::Less),
            (_, Null) => Some(Ordering::Greater),
            (Int(a), Int(b)) => a.partial_cmp(b),
            (Int(a), Real(b)) => (*a as f64).partial_cmp(b),
            (Real(a), Int(b)) => a.partial_cmp(&(*b as f64)),
            (Real(a), Real(b)) => a.partial_cmp(b),
            (Text(a), Text(b)) => a.partial_cmp(b),
            _ => None,
        }
    }
}

impl From<i64> for Datum {
    fn from(v: i64) -> Self {
        Datum::Int(v)
    }
}
impl From<f64> for Datum {
    fn from(v: f64) -> Self {
        Datum::Real(v)
    }
}
impl From<&str> for Datum {
    fn from(v: &str) -> Self {
        Datum::Text(v.to_owned())
    }
}
impl<T: Into<Datum>> From<Option<T>> for Datum {
    fn from(v: Option<T>) -> Self {
        v.map_or(Datum::Null, Into::into)
    }
}

macro_rules! row {
    ($($value:expr),* $(,)?) => { vec![$(Datum::from($value)),*] };
}

struct Table {
    name: &'static str,
    columns: Vec<&'static str>,
    rows: Vec<Vec<Datum>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Aggregate {
    Count,
    Sum,
    Avg,
    Min,
    Max,
}

#[derive(Debug, Clone, PartialEq)]
enum Column {
    Star,
    Plain(String),
    Agg(Aggregate, String),
}

#[derive(Debug, Clone, PartialEq)]
enum Cond {
    Compare(String, String, Datum),
    And(Box<Cond>, Box<Cond>),
    Or(Box<Cond>, Box<Cond>),
    IsNull(String, bool),
}

#[derive(Debug, Default)]
struct Query {
    columns: Vec<Column>,
    table: String,
    filter: Option<Cond>,
    group_by: Option<String>,
    order_by: Option<(String, bool)>,
    limit: Option<usize>,
}

#[derive(Debug)]
struct QueryError(String);

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "query error: {}", self.0)
    }
}

macro_rules! bail {
    ($($arg:tt)*) => { return Err(QueryError(format!($($arg)*))) };
}

fn lex(sql: &str) -> Result<Vec<String>, QueryError> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = sql.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let start = i;
        if c.is_whitespace() {
            i += 1;
            continue;
        } else if c == '\'' {
            i += 1;
            while i < chars.len() && chars[i] != '\'' {
                i += 1;
            }
            if i == chars.len() {
                bail!("string starting at {start} is not closed");
            }
            i += 1;
        } else if c.is_alphanumeric() || c == '_' || c == '.' || (c == '-' && chars.get(i + 1).is_some_and(char::is_ascii_digit)) {
            i += 1;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '.') {
                i += 1;
            }
        } else if "<>!=".contains(c) {
            i += 1;
            if chars.get(i) == Some(&'=') || (c == '<' && chars.get(i) == Some(&'>')) {
                i += 1;
            }
        } else if "(),*".contains(c) {
            i += 1;
        } else {
            bail!("unexpected character {c:?} at {start}");
        }
        tokens.push(chars[start..i].iter().collect());
    }
    Ok(tokens)
}

struct Parser {
    tokens: Vec<String>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&str> {
        self.tokens.get(self.pos).map(|s| s.as_str())
    }

    fn keyword(&mut self, word: &str) -> bool {
        let hit = self.peek().is_some_and(|t| t.eq_ignore_ascii_case(word));
        if hit {
            self.pos += 1;
        }
        hit
    }

    fn expect(&mut self, word: &str) -> Result<(), QueryError> {
        if self.keyword(word) {
            Ok(())
        } else {
            bail!("expected {word} but found {}", self.peek().unwrap_or("the end"))
        }
    }

    fn name(&mut self) -> Result<String, QueryError> {
        match self.peek() {
            Some(t) if t.chars().all(|c| c.is_alphanumeric() || c == '_') && !t.starts_with(|c: char| c.is_ascii_digit()) => {
                self.pos += 1;
                Ok(self.tokens[self.pos - 1].to_lowercase())
            }
            other => bail!("expected a name but found {}", other.unwrap_or("the end")),
        }
    }

    fn column(&mut self) -> Result<Column, QueryError> {
        if self.keyword("*") {
            return Ok(Column::Star);
        }
        let name = self.name()?;
        if !self.keyword("(") {
            return Ok(Column::Plain(name));
        }
        let aggregate = match name.as_str() {
            "count" => Aggregate::Count,
            "sum" => Aggregate::Sum,
            "avg" => Aggregate::Avg,
            "min" => Aggregate::Min,
            "max" => Aggregate::Max,
            other => bail!("unknown function {other}"),
        };
        let inner = if self.keyword("*") { "*".to_string() } else { self.name()? };
        self.expect(")")?;
        Ok(Column::Agg(aggregate, inner))
    }

    fn literal(&mut self) -> Result<Datum, QueryError> {
        let Some(token) = self.tokens.get(self.pos) else { bail!("expected a value") };
        self.pos += 1;
        Ok(if let Some(text) = token.strip_prefix('\'') {
            Datum::Text(text.trim_end_matches('\'').to_string())
        } else if let Ok(i) = token.parse::<i64>() {
            Datum::Int(i)
        } else if let Ok(r) = token.parse::<f64>() {
            Datum::Real(r)
        } else {
            bail!("{token} is not a value")
        })
    }

    fn condition(&mut self) -> Result<Cond, QueryError> {
        let mut left = self.and_condition()?;
        while self.keyword("or") {
            left = Cond::Or(Box::new(left), Box::new(self.and_condition()?));
        }
        Ok(left)
    }

    fn and_condition(&mut self) -> Result<Cond, QueryError> {
        let mut left = self.primary()?;
        while self.keyword("and") {
            left = Cond::And(Box::new(left), Box::new(self.primary()?));
        }
        Ok(left)
    }

    fn primary(&mut self) -> Result<Cond, QueryError> {
        if self.keyword("(") {
            let inner = self.condition()?;
            self.expect(")")?;
            return Ok(inner);
        }
        let column = self.name()?;
        if self.keyword("is") {
            let not = self.keyword("not");
            self.expect("null")?;
            return Ok(Cond::IsNull(column, !not));
        }
        let op = match self.peek() {
            Some(op @ ("=" | "<" | ">" | "<=" | ">=" | "<>" | "!=")) => op.to_string(),
            other => bail!("expected a comparison but found {}", other.unwrap_or("the end")),
        };
        self.pos += 1;
        Ok(Cond::Compare(column, op, self.literal()?))
    }

    fn query(mut self) -> Result<Query, QueryError> {
        let mut query = Query::default();
        self.expect("select")?;
        loop {
            query.columns.push(self.column()?);
            if !self.keyword(",") {
                break;
            }
        }
        self.expect("from")?;
        query.table = self.name()?;
        if self.keyword("where") {
            query.filter = Some(self.condition()?);
        }
        if self.keyword("group") {
            self.expect("by")?;
            query.group_by = Some(self.name()?);
        }
        if self.keyword("order") {
            self.expect("by")?;
            let column = self.name()?;
            let descending = self.keyword("desc") || !(self.keyword("asc") || true);
            query.order_by = Some((column, descending));
        }
        if self.keyword("limit") {
            match self.literal()? {
                Datum::Int(n) if n >= 0 => query.limit = Some(n as usize),
                other => bail!("bad limit {other}"),
            }
        }
        if let Some(extra) = self.peek() {
            bail!("unexpected {extra}");
        }
        Ok(query)
    }
}

impl Table {
    fn index(&self, column: &str) -> Result<usize, QueryError> {
        self.columns
            .iter()
            .position(|c| *c == column)
            .ok_or_else(|| QueryError(format!("table {} has no column {column}", self.name)))
    }

    fn test(&self, cond: &Cond, row: &[Datum]) -> Result<bool, QueryError> {
        Ok(match cond {
            Cond::And(a, b) => self.test(a, row)? && self.test(b, row)?,
            Cond::Or(a, b) => self.test(a, row)? || self.test(b, row)?,
            Cond::IsNull(column, want) => (row[self.index(column)?] == Datum::Null) == *want,
            Cond::Compare(column, op, value) => {
                let cell = &row[self.index(column)?];
                if *cell == Datum::Null {
                    return Ok(false);
                }
                let Some(ordering) = cell.partial_cmp(value) else {
                    bail!("cannot compare {cell} with {value}")
                };
                match op.as_str() {
                    "=" => ordering.is_eq(),
                    "<>" | "!=" => ordering.is_ne(),
                    "<" => ordering.is_lt(),
                    "<=" => ordering.is_le(),
                    ">" => ordering.is_gt(),
                    _ => ordering.is_ge(),
                }
            }
        })
    }

    fn aggregate(&self, kind: Aggregate, column: &str, rows: &[&Vec<Datum>]) -> Result<Datum, QueryError> {
        if column == "*" {
            return match kind {
                Aggregate::Count => Ok(Datum::Int(rows.len() as i64)),
                _ => bail!("only count takes *"),
            };
        }
        let index = self.index(column)?;
        let values: Vec<&Datum> = rows.iter().map(|r| &r[index]).filter(|d| **d != Datum::Null).collect();
        let numbers = || -> Result<Vec<f64>, QueryError> {
            values
                .iter()
                .map(|d| match d {
                    Datum::Int(i) => Ok(*i as f64),
                    Datum::Real(r) => Ok(*r),
                    other => Err(QueryError(format!("{other} is not a number"))),
                })
                .collect()
        };
        let all_int = values.iter().all(|d| matches!(d, Datum::Int(_)));
        Ok(match kind {
            Aggregate::Count => Datum::Int(values.len() as i64),
            Aggregate::Sum if all_int => Datum::Int(numbers()?.iter().sum::<f64>() as i64),
            Aggregate::Sum => Datum::Real(numbers()?.iter().sum()),
            Aggregate::Avg if values.is_empty() => Datum::Null,
            Aggregate::Avg => Datum::Real(numbers()?.iter().sum::<f64>() / values.len() as f64),
            Aggregate::Min => values.iter().copied().min_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal)).cloned().into(),
            Aggregate::Max => values.iter().copied().max_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal)).cloned().into(),
        })
    }

    fn run(&self, query: &Query) -> Result<(Vec<String>, Vec<Vec<Datum>>), QueryError> {
        let mut rows: Vec<&Vec<Datum>> = Vec::new();
        for row in &self.rows {
            if match &query.filter {
                Some(cond) => self.test(cond, row)?,
                None => true,
            } {
                rows.push(row);
            }
        }
        let has_aggregate = query.columns.iter().any(|c| matches!(c, Column::Agg(..)));
        let mut header = Vec::new();
        for column in &query.columns {
            match column {
                Column::Star => header.extend(self.columns.iter().map(|c| c.to_string())),
                Column::Plain(name) => header.push(name.clone()),
                Column::Agg(kind, name) => header.push(format!("{}({name})", format!("{kind:?}").to_lowercase())),
            }
        }
        let mut out: Vec<Vec<Datum>> = Vec::new();
        if has_aggregate || query.group_by.is_some() {
            let mut groups: BTreeMap<String, Vec<&Vec<Datum>>> = BTreeMap::new();
            match &query.group_by {
                Some(column) => {
                    let index = self.index(column)?;
                    for row in rows {
                        groups.entry(row[index].to_string()).or_default().push(row);
                    }
                }
                None => {
                    groups.insert(String::new(), rows);
                }
            }
            for members in groups.values() {
                let mut line = Vec::new();
                for column in &query.columns {
                    match column {
                        Column::Agg(kind, name) => line.push(self.aggregate(*kind, name, members)?),
                        Column::Plain(name) if query.group_by.as_ref() == Some(name) => {
                            line.push(members[0][self.index(name)?].clone());
                        }
                        other => bail!("{other:?} must be in GROUP BY or in an aggregate"),
                    }
                }
                out.push(line);
            }
        } else {
            for row in rows {
                let mut line = Vec::new();
                for column in &query.columns {
                    match column {
                        Column::Star => line.extend(row.iter().cloned()),
                        Column::Plain(name) => line.push(row[self.index(name)?].clone()),
                        Column::Agg(..) => unreachable!(),
                    }
                }
                out.push(line);
            }
        }
        if let Some((column, descending)) = &query.order_by {
            let Some(index) = header.iter().position(|h| h == column) else {
                bail!("cannot order by {column}: not in the result")
            };
            out.sort_by(|a, b| {
                let ordering = a[index].partial_cmp(&b[index]).unwrap_or(Ordering::Equal);
                if *descending { ordering.reverse() } else { ordering }
            });
        }
        out.truncate(query.limit.unwrap_or(usize::MAX));
        Ok((header, out))
    }
}

fn print_result(header: &[String], rows: &[Vec<Datum>]) {
    let widths: Vec<usize> = (0..header.len())
        .map(|i| rows.iter().map(|r| r[i].to_string().len()).chain([header[i].len()]).max().unwrap())
        .collect();
    let line = |cells: Vec<String>| println!("  | {} |", cells.join(" | "));
    line(header.iter().zip(&widths).map(|(h, w)| format!("{h:^w$}")).collect());
    line(widths.iter().map(|w| "-".repeat(*w)).collect());
    for row in rows {
        line(row
            .iter()
            .zip(&widths)
            .map(|(d, &w)| if matches!(d, Datum::Text(_)) { format!("{d:<w$}") } else { format!("{d:>w$}") })
            .collect());
    }
    println!("  {} row{}", rows.len(), if rows.len() == 1 { "" } else { "s" });
}

fn main() {
    let staff = Table {
        name: "staff",
        columns: vec!["id", "name", "dept", "salary", "boss"],
        rows: vec![
            row![1, "Ada", "eng", 120.5, None::<i64>],
            row![2, "Bo", "eng", 95.0, Some(1)],
            row![3, "Cy", "ops", 70.25, Some(1)],
            row![4, "Di", "ops", 82.0, Some(3)],
            row![5, "Eve", "sales", 64.0, Some(1)],
            row![6, "Flo", "eng", 101.0, Some(2)],
            row![7, "Gus", "sales", None::<f64>, Some(5)],
        ],
    };
    let queries = [
        "SELECT * FROM staff",
        "select name, salary from staff where dept = 'eng' order by salary desc",
        "SELECT name FROM staff WHERE salary >= 80 AND (dept = 'ops' OR boss = 1) ORDER BY name",
        "SELECT dept, count(*), avg(salary), max(salary) FROM staff GROUP BY dept ORDER BY dept DESC",
        "SELECT count(*), count(salary), sum(id), min(name), sum(salary) FROM staff",
        "SELECT name, boss FROM staff WHERE boss IS NULL OR salary IS NULL",
        "SELECT id, name FROM staff WHERE id <> 3 ORDER BY id DESC LIMIT 3",
        "SELECT name FROM staff WHERE salary < -1.5",
        "SELECT avg(salary) FROM staff WHERE dept = 'none'",
        "SELECT name FROM staff WHERE name > 3",
        "SELECT nope FROM staff",
        "SELECT name, count(*) FROM staff",
        "SELECT name FROM staff ORDER BY salary",
        "SELECT median(salary) FROM staff",
        "SELECT name FROM staff WHERE",
        "SELECT name FROM staff LIMIT 'x'",
        "SELECT name FROM staff; DROP",
        "SELECT name FROM staff WHERE name = 'open",
    ];
    for sql in queries {
        println!("> {sql}");
        let result = lex(sql)
            .and_then(|tokens| Parser { tokens, pos: 0 }.query())
            .and_then(|query| if query.table == staff.name { staff.run(&query) } else { Err(QueryError(format!("no table {}", query.table))) });
        match result {
            Ok((header, rows)) => print_result(&header, &rows),
            Err(e) => println!("  {e}"),
        }
    }
}
