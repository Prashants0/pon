use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq)]
enum Value { Null, Int(i64), Real(f64), Text(String), Bool(bool) }

impl Display for Value {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Value::Null => f.pad("NULL"),
            Value::Int(i) => f.pad(&i.to_string()),
            Value::Real(r) => f.pad(&format!("{r:.2}")),
            Value::Text(s) => f.pad(s),
            Value::Bool(b) => f.pad(if *b { "yes" } else { "no" }),
        }
    }
}
impl From<i64> for Value { fn from(i: i64) -> Self { Value::Int(i) } }
impl From<f64> for Value { fn from(i: f64) -> Self { Value::Real(i) } }
impl From<&str> for Value { fn from(i: &str) -> Self { Value::Text(i.into()) } }
impl From<bool> for Value { fn from(i: bool) -> Self { Value::Bool(i) } }
impl<T: Into<Value>> From<Option<T>> for Value { fn from(o: Option<T>) -> Self { o.map_or(Value::Null, Into::into) } }
impl PartialOrd for Value {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => a.partial_cmp(b),
            (Value::Real(a), Value::Real(b)) => a.partial_cmp(b),
            (Value::Int(a), Value::Real(b)) => (*a as f64).partial_cmp(b),
            (Value::Real(a), Value::Int(b)) => a.partial_cmp(&(*b as f64)),
            (Value::Text(a), Value::Text(b)) => a.partial_cmp(b),
            (Value::Bool(a), Value::Bool(b)) => a.partial_cmp(b),
            _ => None,
        }
    }
}

#[derive(Debug, PartialEq)]
enum DbError { Duplicate(u32), NoSuchColumn(String), Arity { want: usize, got: usize }, Parse(String) }
impl Display for DbError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(id) => write!(f, "row {id} is already there"),
            Self::NoSuchColumn(c) => write!(f, "no column {c:?}"),
            Self::Arity { want, got } => write!(f, "{got} values for {want} columns"),
            Self::Parse(s) => write!(f, "cannot parse {s:?}"),
        }
    }
}
impl Error for DbError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Op { Eq, Lt, Gt }
struct Filter { column: String, op: Op, value: Value }
impl FromStr for Filter {
    type Err = DbError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || DbError::Parse(s.to_string());
        let at = s.find(['=', '<', '>']).ok_or_else(err)?;
        let (column, rest) = s.split_at(at);
        let mut rest = rest.chars();
        let op = match rest.next() { Some('=') => Op::Eq, Some('<') => Op::Lt, Some('>') => Op::Gt, _ => unreachable!() };
        let raw = rest.as_str().trim();
        let value = raw.parse::<i64>().map(Value::Int).or_else(|_| raw.parse::<f64>().map(Value::Real)).or_else(|_| raw.parse::<bool>().map(Value::Bool)).unwrap_or_else(|_| Value::Text(raw.trim_matches('"').to_owned()));
        if column.trim().is_empty() { return Err(err()); }
        Ok(Filter { column: column.trim().to_owned(), op, value })
    }
}

struct Table { columns: Vec<&'static str>, rows: BTreeMap<u32, Vec<Value>>, next: u32, index: HashMap<String, HashSet<u32>> }
impl Table {
    fn new(columns: &[&'static str]) -> Self { Table { columns: columns.to_vec(), rows: BTreeMap::new(), next: 1, index: HashMap::with_capacity(16) } }
    fn insert_at(&mut self, id: u32, row: Vec<Value>) -> Result<u32, DbError> {
        if row.len() != self.columns.len() { return Err(DbError::Arity { want: self.columns.len(), got: row.len() }); }
        match self.rows.entry(id) {
            Entry::Occupied(_) => return Err(DbError::Duplicate(id)),
            Entry::Vacant(v) => {
                for t in row.iter().filter_map(|v| if let Value::Text(t) = v { Some(t) } else { None }) { self.index.entry(t.to_lowercase()).or_default().insert(id); }
                v.insert(row);
            }
        }
        self.next = self.next.max(id + 1);
        Ok(id)
    }
    fn insert(&mut self, row: Vec<Value>) -> Result<u32, DbError> { self.insert_at(self.next, row) }
    fn column(&self, name: &str) -> Result<usize, DbError> { self.columns.iter().position(|c| c.eq_ignore_ascii_case(name)).ok_or_else(|| DbError::NoSuchColumn(name.to_string())) }
    fn select<'t>(&'t self, filters: &[Filter]) -> Result<Vec<(u32, &'t [Value])>, DbError> {
        let tests: Vec<(usize, &Filter)> = filters.iter().map(|f| Ok((self.column(&f.column)?, f))).collect::<Result<_, DbError>>()?;
        Ok(self.rows.iter().filter(|(_, r)| tests.iter().all(|(i, f)| match f.op { Op::Eq => r[*i] == f.value, Op::Lt => r[*i] < f.value, Op::Gt => r[*i] > f.value })).map(|(id, r)| (*id, r.as_slice())).collect())
    }
    fn group_sum(&self, by: &str, of: &str) -> Result<BTreeMap<String, (usize, f64)>, DbError> {
        let (by, of) = (self.column(by)?, self.column(of)?);
        Ok(self.rows.values().fold(BTreeMap::new(), |mut m, r| {
            let e = m.entry(r[by].to_string()).or_insert((0, 0.0));
            e.0 += 1;
            e.1 += match r[of] { Value::Int(i) => i as f64, Value::Real(x) => x, _ => 0.0 };
            m
        }))
    }
    fn show(&self, rows: &[(u32, &[Value])]) {
        let widths: Vec<usize> = (0..self.columns.len()).map(|i| rows.iter().map(|r| format!("{}", r.1[i]).chars().count()).chain(std::iter::once(self.columns[i].len())).max().unwrap()).collect();
        println!("{:>3} | {}", "id", self.columns.iter().zip(&widths).map(|(c, &w)| format!("{c:<w$}")).collect::<Vec<_>>().join(" | "));
        println!("{}", "-".repeat(6 + widths.iter().sum::<usize>() + 3 * (widths.len() - 1)));
        for (id, row) in rows { println!("{id:>3} | {}", row.iter().zip(widths.iter()).map(|(v, w)| if matches!(v, Value::Int(_) | Value::Real(_)) { format!("{v:>w$}", w = *w) } else { format!("{v:<w$}", w = *w) }).collect::<Vec<_>>().join(" | ")); }
    }
}
macro_rules! row { ($($v:expr),* $(,)?) => { vec![$(Value::from($v)),*] } }

fn main() -> Result<(), Box<dyn Error>> {
    let mut t = Table::new(&["name", "city", "age", "score", "active"]);
    for r in [row!["Ada", "London", 36, 9.5, true], row!["Grace", "New York", 85, 8.25, false], row!["Linus", "Helsinki", 54, Some(7.0), true], row!["Barbara", "Los Angeles", 68, None::<f64>, true], row!["Edsger", "Austin", 72, 9.0, false], row!["Alan", "London", 41, 9.9, true]] { t.insert(r)?; }
    println!("{:?}", t.insert_at(3, row!["X", "Y", 1, 1.0, false]));
    match t.insert(row![1, 2]) { Err(e @ DbError::Arity { .. }) => println!("error: {e}"), other => println!("{other:?}") }
    println!("{}", t.insert_at(10, row!["Dennis", "london", 70, 9.1, false])?);
    let filters: Vec<Filter> = "age>40, active = true".split(", ").map(str::parse).collect::<Result<_, _>>()?;
    t.show(&t.select(&filters)?);
    t.show(&t.select(&["score<9".parse()?])?);
    for (k, (n, sum)) in &t.group_sum("city", "age")? { println!("{k:.<12}{n} {:.1}", sum / *n as f64); }
    let mut ids: Vec<_> = t.index["london"].iter().copied().collect(); ids.sort();
    println!("{ids:?} next {}", t.next);
    let gone = t.rows.split_off(&5); println!("{} left, {:?}", t.rows.len(), gone.keys().collect::<Vec<_>>());
    if let Some(mut e) = t.rows.first_entry() { e.get_mut()[2] = Value::Int(37); println!("{:?}", e.get()); }
    println!("{:?} {:?}", t.select(&["wage>3".parse()?]).unwrap_err(), "nothing".parse::<Filter>().map(|f| f.op));
    let e: Box<dyn Error> = Box::new(DbError::Parse("q".into())); println!("{e} {:?}", e.downcast_ref::<DbError>());
    Ok(())
}
