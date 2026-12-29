use std::collections::BTreeMap;

const CSV_DATA: &str = "\
department,employee,score
Engineering,Maya,92.5
Engineering,Noah,84.0
Design,Elena,88.0
Engineering,bad_row_missing_column
Sales,Liam,76.5
Design,Omar,not_a_number
Sales,Chloe,91.0
,Ghost,70.0
Design,Priya,95.5
Engineering,Toby,89.0
Sales,Zoe,83.5
Design,Sam,81.0
Engineering,Ava,96.0,extra_field
Sales,Ben,79.0
Design,Kai,90.5
Engineering,Leo,87.5";

struct ParseError {
    line: usize,
    reason: String,
    raw: String,
}

fn parse_csv(input: &str) -> (BTreeMap<String, Vec<f64>>, Vec<ParseError>) {
    let mut groups: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut errors = Vec::new();

    for (idx, line) in input.lines().enumerate().skip(1) {
        let line_no = idx + 1;
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        if fields.len() != 3 {
            errors.push(ParseError {
                line: line_no,
                reason: format!("expected 3 columns, found {}", fields.len()),
                raw: line.to_string(),
            });
            continue;
        }
        if fields[0].is_empty() || fields[1].is_empty() {
            errors.push(ParseError {
                line: line_no,
                reason: "department and employee must not be empty".to_string(),
                raw: line.to_string(),
            });
            continue;
        }
        match fields[2].parse::<f64>() {
            Ok(score) if score.is_finite() => {
                groups.entry(fields[0].to_string()).or_default().push(score);
            }
            _ => errors.push(ParseError {
                line: line_no,
                reason: format!("invalid numeric score '{}'", fields[2]),
                raw: line.to_string(),
            }),
        }
    }
    (groups, errors)
}

fn summarize(values: &[f64]) -> (f64, f64, f64) {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);

    let sum: f64 = sorted.iter().sum();
    let mean = sum / sorted.len() as f64;
    let mid = sorted.len() / 2;
    let median = if sorted.len() % 2 == 1 {
        sorted[mid]
    } else {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    };
    let highest = *sorted.last().expect("non-empty group");
    (mean, median, highest)
}

fn main() {
    let (groups, errors) = parse_csv(CSV_DATA);
    let valid_count: usize = groups.values().map(Vec::len).sum();

    println!("CSV Parse Report: {valid_count} valid rows, {} errors", errors.len());
    println!();
    println!("Errors:");
    for err in &errors {
        println!("  line {:>2}: {} -> \"{}\"", err.line, err.reason, err.raw);
    }

    println!();
    println!("Group Statistics:");
    println!("{:<14} {:>5} {:>8} {:>8} {:>9}", "Department", "Count", "Mean", "Median", "Highest");
    println!("{}", "-".repeat(48));

    for (dept, scores) in &groups {
        let (mean, median, highest) = summarize(scores);
        println!(
            "{:<14} {:>5} {:>8.2} {:>8.2} {:>9.2}",
            dept,
            scores.len(),
            mean,
            median,
            highest,
        );
    }
}
