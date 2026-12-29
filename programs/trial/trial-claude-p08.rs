//! Reads CSV text with broken lines and prints statistics for each group.

use std::collections::BTreeMap;
use std::fmt;

const DATA: &str = "\
city,station,temperature
Oslo,North,4.5
Oslo,Harbour,6.1
Cairo,Airport,31.0
Cairo,Centre,thirty
Lima,Coast,19.4
Oslo,Forest
Lima,\"Hill, upper\",15.2

Cairo,West,29.5
,Unknown,12.0
Lima,Port,18.8
Oslo,South,5.2
Cairo,\"East,33.1
Lima,Market,20.1,extra
Cairo,\"The \"\"Old\"\" Gate\",34.2
Oslo,Hill,NaN
Oslo,Airport,3.9
";

#[derive(Debug)]
struct Record {
    city: String,
    station: String,
    temperature: f64,
}

#[derive(Debug)]
enum LineError {
    FieldCount(usize),
    EmptyField(&'static str),
    BadNumber(String),
    OpenQuote,
}

impl fmt::Display for LineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LineError::FieldCount(n) => write!(f, "expected 3 fields, found {n}"),
            LineError::EmptyField(name) => write!(f, "the field '{name}' is empty"),
            LineError::BadNumber(text) => write!(f, "'{text}' is not a temperature"),
            LineError::OpenQuote => write!(f, "a quote is never closed"),
        }
    }
}

/// Splits one line; quoted fields may hold commas and doubled quotes.
fn split_fields(line: &str) -> Result<Vec<String>, LineError> {
    let mut fields = vec![];
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.next_if_eq(&'"').is_some() => field.push('"'),
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    if quoted {
        return Err(LineError::OpenQuote);
    }
    fields.push(field);
    Ok(fields)
}

fn parse_record(line: &str) -> Result<Record, LineError> {
    let fields = split_fields(line)?;
    let [city, station, temperature]: [String; 3] =
        fields.try_into().map_err(|f: Vec<String>| LineError::FieldCount(f.len()))?;
    if city.is_empty() {
        return Err(LineError::EmptyField("city"));
    }
    match temperature.trim().parse::<f64>() {
        Ok(value) if value.is_finite() => Ok(Record { city, station, temperature: value }),
        _ => Err(LineError::BadNumber(temperature)),
    }
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

/// The middle of a sorted list that is not empty.
fn median(sorted: &[f64]) -> f64 {
    let middle = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[middle]
    } else {
        (sorted[middle - 1] + sorted[middle]) / 2.0
    }
}

fn main() {
    let mut groups: BTreeMap<String, Vec<Record>> = BTreeMap::new();
    let mut errors = Vec::new();

    let lines = DATA.lines().enumerate().skip(1).filter(|(_, line)| !line.trim().is_empty());
    for (index, line) in lines {
        match parse_record(line) {
            Ok(record) => groups.entry(record.city.clone()).or_default().push(record),
            Err(error) => errors.push((index + 1, error)),
        }
    }

    println!("{} broken lines:", errors.len());
    for (number, error) in &errors {
        println!("  line {number:>2}: {error}");
    }

    println!("\n{:<6} {:>5} {:>7} {:>7} {:>8}  at", "City", "Count", "Mean", "Median", "Highest");
    for (city, records) in &mut groups {
        records.sort_by(|a, b| a.temperature.total_cmp(&b.temperature));
        let values: Vec<f64> = records.iter().map(|r| r.temperature).collect();
        if let Some(highest) = records.last() {
            println!(
                "{city:<6} {:>5} {:>7.2} {:>7.2} {:>8.1}  {}",
                values.len(),
                mean(&values),
                median(&values),
                highest.temperature,
                highest.station
            );
        }
    }
    let good: usize = groups.values().map(Vec::len).sum();
    println!("\n{good} good records in {} cities", groups.len());
}
