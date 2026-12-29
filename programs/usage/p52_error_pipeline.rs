use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::num::ParseIntError;

#[derive(Debug)]
enum AppError {
    MissingField { line: usize, field: &'static str },
    ParseInt { line: usize, source: ParseIntError },
    OutOfRange { line: usize, field: &'static str, value: i64 },
    DuplicateId { line: usize, id: u32 },
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingField { line, field } => write!(f, "line {line}: missing {field}"),
            Self::ParseInt { line, source } => write!(f, "line {line}: int parse error: {source}"),
            Self::OutOfRange { line, field, value } => {
                write!(f, "line {line}: {field}={value} out of range")
            }
            Self::DuplicateId { line, id } => write!(f, "line {line}: duplicate id {id}"),
        }
    }
}

impl Error for AppError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::ParseInt { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[derive(Debug)]
struct Record {
    id: u32,
    name: String,
    score: i64,
}

fn parse_line(line_no: usize, raw: &str) -> Result<Record, AppError> {
    let mut parts = raw.split(',');
    let id_str = parts
        .next()
        .filter(|s| !s.is_empty())
        .ok_or(AppError::MissingField { line: line_no, field: "id" })?;
    let name = parts
        .next()
        .filter(|s| !s.is_empty())
        .ok_or(AppError::MissingField { line: line_no, field: "name" })?;
    let score_str = parts
        .next()
        .filter(|s| !s.is_empty())
        .ok_or(AppError::MissingField { line: line_no, field: "score" })?;

    let id: u32 = id_str
        .trim()
        .parse()
        .map_err(|source| AppError::ParseInt { line: line_no, source })?;
    let score: i64 = score_str
        .trim()
        .parse()
        .map_err(|source| AppError::ParseInt { line: line_no, source })?;

    if !(0..=100).contains(&score) {
        return Err(AppError::OutOfRange { line: line_no, field: "score", value: score });
    }
    Ok(Record { id, name: name.trim().to_string(), score })
}

fn ingest(input: &str) -> Result<BTreeMap<u32, Record>, AppError> {
    let mut map = BTreeMap::new();
    for (idx, line) in input.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let rec = parse_line(idx + 1, trimmed)?;
        if map.contains_key(&rec.id) {
            return Err(AppError::DuplicateId { line: idx + 1, id: rec.id });
        }
        map.insert(rec.id, rec);
    }
    Ok(map)
}

fn main() {
    let good = "\
# id,name,score
10,Alice,92
20,Bob,85
30,Carol,100
";
    match ingest(good) {
        Ok(db) => {
            let avg = db.values().map(|r| r.score).sum::<i64>() as f64 / db.len() as f64;
            println!("loaded {} records, avg={avg:.2}", db.len());
        }
        Err(e) => println!("unexpected err: {e}"),
    }

    let bad_cases = [
        ("missing", "10,Alice"),
        ("bad_int", "10,Alice,ninety"),
        ("range", "10,Alice,150"),
        ("dup", "10,Alice,80\n10,Bob,90"),
    ];
    for (label, text) in bad_cases {
        match ingest(text) {
            Ok(_) => println!("{label}: ok"),
            Err(e) => println!("{label}: err={e} has_source={}", e.source().is_some()),
        }
    }
}
