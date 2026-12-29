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
const SAMPLE: &str = "GET /doc?q=1 HTTP/1.1\r\nHost: test\r\nAccept: text/plain\r\nAccept: image/png\r\n\r\nabc";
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

    let mut lines = text.lines();
    let first =
        lines.next().ok_or_else(|| invalid(1, "empty request"))?;
    let parts: Vec<_> = first.split_whitespace().collect();
    let [method, path, version] = parts.as_slice() else {
        return Err(invalid(1, "bad request line"));
    };
    if !version.starts_with("HTTP/") {
        return Err(invalid(1, "expected HTTP version"));
    }
    out.add("method", method);
    out.add("target", path);
    out.add("version", version);
    let mut last = 1;
    for line in lines.by_ref() {
        last += 1;
        if line.is_empty() {
            break;
        }
        let (key, value) = line
            .split_once(':')
            .ok_or_else(|| invalid(last, "missing colon"))?;
        if !key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        {
            return Err(invalid(last, "invalid header"));
        }
        out.add(&key.to_ascii_lowercase(), value);
    }
    let body = lines.collect::<Vec<_>>().join("\n");
    out.add("body", &body);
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
        assert!(parse("GET").is_err());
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
