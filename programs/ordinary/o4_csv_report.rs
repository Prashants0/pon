// Reads sales records in CSV form (with quoted fields), groups them and prints a report.
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, PartialEq)]
enum CsvError {
    UnclosedQuote { line: usize },
    WrongFieldCount { line: usize, expected: usize, found: usize },
    BadNumber { line: usize, column: &'static str, text: String },
    Empty,
}

impl fmt::Display for CsvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CsvError::UnclosedQuote { line } => write!(f, "line {line}: quote is not closed"),
            CsvError::WrongFieldCount { line, expected, found } => {
                write!(f, "line {line}: expected {expected} fields, found {found}")
            }
            CsvError::BadNumber { line, column, text } => {
                write!(f, "line {line}: column {column}: `{text}` is not a number")
            }
            CsvError::Empty => write!(f, "no records"),
        }
    }
}

impl std::error::Error for CsvError {}

fn split_record(line: &str, line_no: usize) -> Result<Vec<String>, CsvError> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, in_quotes) {
            ('"', true) => {
                if chars.peek() == Some(&'"') {
                    current.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            }
            ('"', false) => in_quotes = true,
            (',', false) => fields.push(std::mem::take(&mut current)),
            (other, _) => current.push(other),
        }
    }
    if in_quotes {
        return Err(CsvError::UnclosedQuote { line: line_no });
    }
    fields.push(current);
    Ok(fields)
}

#[derive(Debug, Clone)]
struct Sale {
    region: String,
    product: String,
    units: u32,
    unit_price_cents: u64,
}

impl Sale {
    fn total(&self) -> u64 {
        self.units as u64 * self.unit_price_cents
    }
}

fn parse_price(text: &str, line: usize) -> Result<u64, CsvError> {
    let bad = || CsvError::BadNumber { line, column: "price", text: text.to_string() };
    let (whole, frac) = match text.split_once('.') {
        Some((w, f)) => (w, f),
        None => (text, "0"),
    };
    let whole: u64 = whole.trim().parse().map_err(|_| bad())?;
    let mut frac_digits: String = frac.chars().take(2).collect();
    while frac_digits.len() < 2 {
        frac_digits.push('0');
    }
    let frac: u64 = frac_digits.parse().map_err(|_| bad())?;
    Ok(whole * 100 + frac)
}

fn parse_sales(text: &str) -> Result<Vec<Sale>, CsvError> {
    let mut lines = text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty());
    let (_, header) = lines.next().ok_or(CsvError::Empty)?;
    let expected = split_record(header, 1)?.len();
    let mut sales = Vec::new();
    for (i, line) in lines {
        let line_no = i + 1;
        let fields = split_record(line, line_no)?;
        if fields.len() != expected {
            return Err(CsvError::WrongFieldCount { line: line_no, expected, found: fields.len() });
        }
        let units = fields[2].trim().parse::<u32>().map_err(|_| CsvError::BadNumber {
            line: line_no,
            column: "units",
            text: fields[2].clone(),
        })?;
        sales.push(Sale {
            region: fields[0].trim().to_string(),
            product: fields[1].trim().to_string(),
            units,
            unit_price_cents: parse_price(&fields[3], line_no)?,
        });
    }
    if sales.is_empty() {
        return Err(CsvError::Empty);
    }
    Ok(sales)
}

fn money(cents: u64) -> String {
    let whole = (cents / 100).to_string();
    let mut grouped = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    format!("{grouped}.{:02}", cents % 100)
}

#[derive(Default)]
struct Summary {
    units: u32,
    total: u64,
    best: Option<(String, u64)>,
}

fn summarize<'a, K: Ord + Clone>(
    sales: &'a [Sale],
    key: impl Fn(&'a Sale) -> K,
    label: impl Fn(&'a Sale) -> &'a str,
) -> BTreeMap<K, Summary> {
    let mut map: BTreeMap<K, Summary> = BTreeMap::new();
    for sale in sales {
        let entry = map.entry(key(sale)).or_default();
        entry.units += sale.units;
        entry.total += sale.total();
        let better = match &entry.best {
            Some((_, t)) => sale.total() > *t,
            None => true,
        };
        if better {
            entry.best = Some((label(sale).to_string(), sale.total()));
        }
    }
    map
}

fn print_report(title: &str, rows: &BTreeMap<String, Summary>, grand: u64) {
    println!("== {title} ==");
    let width = rows.keys().map(|k| k.chars().count()).max().unwrap_or(0).max(6);
    println!("{:<width$} | {:>6} | {:>12} | {:>6} | best", "name", "units", "total", "share");
    println!("{}", "-".repeat(width + 42));
    for (name, s) in rows {
        let share = s.total as f64 * 100.0 / grand as f64;
        let best = s.best.as_ref().map(|(n, t)| format!("{n} ({})", money(*t))).unwrap_or_default();
        println!("{name:<width$} | {:>6} | {:>12} | {share:>5.1}% | {best}", s.units, money(s.total));
    }
    println!();
}

const DATA: &str = "\
region,product,units,price
North,Widget,120,2.50
North,\"Gadget, large\",15,149.99
South,Widget,300,2.45
South,Gizmo,42,19.9
East,\"The \"\"Best\"\" Gizmo\",7,1200
East,Widget,90,2.5
North,Gizmo,61,19.90
West,Gadget,1,99

South,\"Gadget, large\",22,151.00
";

fn main() {
    let sales = match parse_sales(DATA) {
        Ok(s) => s,
        Err(e) => {
            println!("error: {e}");
            return;
        }
    };
    let grand: u64 = sales.iter().map(Sale::total).sum();
    println!("{} records, grand total {}\n", sales.len(), money(grand));
    let by_region = summarize(&sales, |s| s.region.clone(), |s| &s.product);
    print_report("by region", &by_region, grand);
    let by_product = summarize(&sales, |s| s.product.clone(), |s| &s.region);
    print_report("by product", &by_product, grand);

    let mut top: Vec<&Sale> = sales.iter().collect();
    top.sort_by(|a, b| b.total().cmp(&a.total()).then_with(|| a.product.cmp(&b.product)));
    println!("top 3 sales:");
    for (rank, s) in top.iter().take(3).enumerate() {
        println!("  {}. {:<20} {:>5} x {:>8} = {:>10}", rank + 1, s.product, s.units, money(s.unit_price_cents), money(s.total()));
    }

    let bad_inputs = [
        "a,b,c,d\nx,\"y,1,2\n",
        "a,b,c,d\nx,y,1\n",
        "a,b,c,d\nx,y,many,2\n",
        "a,b,c,d\nx,y,3,2.x\n",
        "a,b,c,d\n\n",
        "",
    ];
    println!("\nerrors:");
    for input in bad_inputs {
        match parse_sales(input) {
            Ok(v) => println!("  unexpectedly parsed {} records", v.len()),
            Err(e) => {
                let boxed: Box<dyn std::error::Error> = Box::new(e);
                println!("  {boxed}");
            }
        }
    }
}
