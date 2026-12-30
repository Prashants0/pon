//! Reads CSV with quoted fields and prints it as an aligned table with sums.
use std::collections::HashMap;
use std::error::Error;
use std::fmt;

#[derive(Debug)]
struct CsvError { line: usize, kind: ErrorKind }

#[derive(Debug)]
enum ErrorKind { OpenQuote, Columns { expected: usize, found: usize }, Number(std::num::ParseFloatError) }

impl fmt::Display for CsvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: ", self.line)?;
        match &self.kind {
            ErrorKind::OpenQuote => f.write_str("quote is never closed"),
            ErrorKind::Columns { expected, found } => write!(f, "expected {expected} columns, found {found}"),
            ErrorKind::Number(e) => write!(f, "{e}"),
        }
    }
}
impl Error for CsvError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        if let ErrorKind::Number(e) = &self.kind { Some(e) } else { None }
    }
}

#[derive(Debug, Default)]
struct Table { header: Vec<String>, rows: Vec<Vec<String>> }

fn split_records(text: &str) -> Result<Vec<Vec<String>>, CsvError> {
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut line = 1;
    let mut opened = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => { chars.next(); field.push('"'); }
            ('"', _) => { quoted = !quoted; opened = line; }
            (',', false) => record.push(std::mem::take(&mut field)),
            ('\n', false) => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::replace(&mut record, Vec::new()));
                line += 1;
            }
            ('\r', false) => {}
            (c, _) => { if c == '\n' { line += 1; } field.push(c) }
        }
    }
    if quoted { return Err(CsvError { line: opened, kind: ErrorKind::OpenQuote }); }
    if !field.is_empty() || !record.is_empty() { record.push(field); records.push(record); }
    Ok(records)
}

impl Table {
    fn parse(text: &str) -> Result<Self, CsvError> {
        let mut records = split_records(text)?.into_iter();
        let header = records.next().unwrap_or_default();
        let rows = records
            .enumerate()
            .map(|(i, r)| if r.len() == header.len() { Ok(r) } else { Err(CsvError { line: i + 2, kind: ErrorKind::Columns { expected: header.len(), found: r.len() } }) })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Table { header, rows })
    }
    fn column(&self, name: &str) -> Option<impl Iterator<Item = &str> + '_> {
        let at = self.header.iter().position(|h| h == name)?;
        Some(self.rows.iter().map(move |r| r[at].as_str()))
    }
    fn sum(&self, name: &str) -> Result<f64, Box<dyn Error>> {
        let col = self.column(name).ok_or_else(|| format!("no column {name:?}"))?;
        let mut total = 0.0;
        for (i, cell) in col.enumerate() {
            total += cell.trim().parse::<f64>().map_err(|e| CsvError { line: i + 2, kind: ErrorKind::Number(e) })?;
        }
        Ok(total)
    }
    fn group_by(&self, key: &str, value: &str) -> HashMap<&str, Vec<&str>> {
        let mut out: HashMap<&str, Vec<&str>> = HashMap::new();
        if let (Some(k), Some(v)) = (self.column(key), self.column(value)) {
            for (k, v) in k.zip(v) { out.entry(k).or_default().push(v); }
        }
        out
    }
}

impl fmt::Display for Table {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let widths: Vec<usize> = (0..self.header.len())
            .map(|i| std::iter::once(&self.header).chain(&self.rows).map(|r| r[i].chars().count()).max().unwrap_or(0))
            .collect();
        let line = |f: &mut fmt::Formatter<'_>, row: &[String]| -> fmt::Result {
            for (cell, w) in row.iter().zip(&widths) {
                let cell = cell.replace('\n', "\\n");
                if cell.parse::<f64>().is_ok() { write!(f, "| {cell:>w$} ")?; } else { write!(f, "| {cell:<w$} ", w = *w)?; }
            }
            writeln!(f, "|")
        };
        line(f, &self.header)?;
        writeln!(f, "|{}|", widths.iter().map(|w| "-".repeat(w + 2)).collect::<Vec<_>>().join("+"))?;
        self.rows.iter().try_for_each(|r| line(f, r))
    }
}

const DATA: &str = "city,country,people,note\r\n\"Bern\",CH,134.5,capital\n\"Zürich\",CH,421,\"says \"\"hi\"\", often\"\nOslo,NO,709,\"two\nlines\"\nPokhara,NP,599,\n";

fn main() {
    let table = Table::parse(DATA).expect("the sample is fine");
    print!("{table}");
    println!("people: {:.1}", table.sum("people").unwrap());
    let groups = table.group_by("country", "city");
    let mut keys: Vec<_> = groups.iter().collect();
    keys.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));
    for (k, v) in keys { println!("{k}: {}", v.join(" + ")); }
    for bad in ["a,b\n1\n", "a\n\"x", "a,b\n1,2\n3,x\n"] {
        match Table::parse(bad) {
            Err(e) => println!("error: {e}"),
            Ok(t) => match t.sum("b") {
                Ok(n) => println!("sum {n}"),
                Err(e) => {
                    println!("error: {e} (source: {:?})", e.source().map(|s| s.to_string()));
                    if let Some(c) = e.downcast_ref::<CsvError>() { println!("  in line {}", c.line); }
                }
            },
        }
    }
    println!("{}", table.sum("nope").unwrap_err());
}
