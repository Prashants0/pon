use std::{
    collections::BTreeMap,
    env,
    error::Error,
    fmt, fs,
    io::{self, Read},
};
#[derive(Debug)]
struct Invalid {
    line: usize,
    reason: String,
}
impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.reason)
    }
}
impl Error for Invalid {}
fn invalid(line: usize, reason: &str) -> Invalid {
    Invalid {
        line,
        reason: reason.to_owned(),
    }
}
const SAMPLE: &str =
    "GET / 200 35\nGET / 403 1\nPOST /a 201 21\nGET / 200 54";
fn read_input() -> Result<String, Box<dyn Error>> {
    match env::args().nth(1).as_deref() {
        None => Ok(SAMPLE.to_string()),
        Some("-") => {
            let mut text = String::new();
            io::stdin().read_to_string(&mut text)?;
            Ok(text)
        }
        Some(path) => Ok(fs::read_to_string(path)?),
    }
}
#[derive(Default)]
struct Report {
    rows: Vec<(String, String)>,
}
impl Report {
    fn add(&mut self, key: &str, value: &str) {
        self.rows
            .push((key.trim().to_string(), value.trim().to_string()));
    }
    fn counts(&self) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        for (k, _) in &self.rows {
            *counts.entry(k.clone()).or_insert(0) += 1;
        }
        counts
    }
    fn show(&self, sorted: bool) {
        let mut rows = self.rows.clone();
        if sorted {
            rows.sort();
        }
        let width = rows
            .iter()
            .map(|(key, _)| key.chars().count())
            .max()
            .unwrap_or(0);
        for (k, v) in rows {
            println!("{k:width$} | {v}");
        }
        println!(
            "{} rows, {} distinct keys",
            self.rows.len(),
            self.counts().len()
        );
        for (key, count) in self.counts() {
            if count > 1 {
                println!("{key} occurs {count} times");
            }
        }
    }
}
fn parse(text: &str) -> Result<Report, Invalid> {
    let mut out = Report::default();

    let mut groups = BTreeMap::<String, Vec<u64>>::new();
    for (i, line) in text.lines().enumerate() {
        let words: Vec<_> = line.split_whitespace().collect();
        let [method, path, status, latency] = words.as_slice() else {
            return Err(invalid(i + 1, "expected four columns"));
        };
        let parse = |s: &str| {
            s.parse::<u64>()
                .map_err(|_| invalid(i + 1, "expected number"))
        };
        let code = parse(status)?;
        if !(100..600).contains(&code) {
            return Err(invalid(i + 1, "bad status"));
        }
        let group = format!("{method} {path} {}xx", code / 100);
        groups.entry(group).or_default().push(parse(latency)?);
    }
    for (k, mut values) in groups {
        values.sort_unstable();
        let n = values.len();
        let mean = values.iter().sum::<u64>() / n as u64;
        let p95 = values[(95 * n).div_ceil(100) - 1];
        out.add(&k, &format!("n={n} mean={mean} p95={p95}"));
    }
    Ok(out)
}
fn main() -> Result<(), Box<dyn Error>> {
    let input = read_input()?;
    let report = parse(&input)?;
    report.show(env::args().any(|s| s == "--sort"));
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sample() {
        let report = parse(SAMPLE).unwrap();
        assert!(!report.rows.is_empty());
        assert_eq!(
            report.counts().values().sum::<usize>(),
            report.rows.len()
        );
    }
    #[test]
    fn repeated_keys() {
        let mut r = Report::default();
        r.add(" x ", "a");
        r.add("x", "b");
        assert_eq!(r.counts()["x"], 2);
    }
    #[test]
    fn malformed() {
        assert!(parse("GET / bad 3").is_err());
    }

    #[test]
    fn blank_report() {
        let report = Report::default();
        assert!(report.rows.is_empty());
        assert!(report.counts().is_empty());
    }

    #[test]
    fn trims_both_columns() {
        let mut report = Report::default();
        report.add(" a ", " b ");
        assert_eq!(report.rows[0].0, "a");
        assert_eq!(report.rows[0].1, "b");
    }
}
