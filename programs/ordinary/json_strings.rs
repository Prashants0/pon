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
    "{\"city\":\"Paris\",\"msg\":\"a,b\",\"x\":\"hello\\\\world\"}";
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

    fn string(
        it: &mut std::iter::Peekable<std::str::Chars<'_>>,
    ) -> Result<String, Invalid> {
        if it.next() != Some('"') {
            return Err(invalid(1, "expected string"));
        }
        let mut s = String::new();
        while let Some(c) = it.next() {
            match c {
                '"' => return Ok(s),
                '\\' => match it.next() {
                    Some('n') => s.push('\n'),
                    Some('t') => s.push('\t'),
                    Some(c @ ('"' | '\\' | '/')) => s.push(c),
                    _ => return Err(invalid(1, "bad escape")),
                },
                _ => s.push(c),
            }
        }
        Err(invalid(1, "unterminated string"))
    }
    let mut it = text.trim().chars().peekable();
    if it.next() != Some('{') {
        return Err(invalid(1, "expected object"));
    }
    loop {
        while it.peek().is_some_and(|c| c.is_whitespace()) {
            it.next();
        }
        if it.peek() == Some(&'}') && out.rows.is_empty() {
            it.next();
            break;
        }
        let k = string(&mut it)?;
        if it.find(|c| !c.is_whitespace()) != Some(':') {
            return Err(invalid(1, "expected colon"));
        }
        while it.peek().is_some_and(|c| c.is_whitespace()) {
            it.next();
        }
        out.add(&k, &string(&mut it)?);
        match it.find(|c| !c.is_whitespace()) {
            Some(',') => (),
            Some('}') => break,
            _ => return Err(invalid(1, "expected comma or end")),
        }
    }
    if it.any(|c| !c.is_whitespace()) {
        return Err(invalid(1, "trailing input"));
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
        assert!(parse("{\"a\":2}").is_err());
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
