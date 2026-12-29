use std::collections::BTreeMap;

const CSV: &str = r#"group,score
North,12
South,20
North,18
South,unknown
"East, upper",9
North,7
,14
South,22
West,4,5
"East, upper",15
North,13
South,NaN
"Broken,99
West
South,17"#;

fn record(line: &str) -> Result<(String, f64), &'static str> {
    let mut chars = line.chars().peekable();
    let mut group = String::new();
    if chars.next_if_eq(&'"').is_some() {
        loop {
            match chars.next() {
                Some('"') if chars.next_if_eq(&'"').is_some() => group.push('"'),
                Some('"') => break,
                Some(c) => group.push(c),
                None => return Err("unclosed quote"),
            }
        }
    } else {
        while let Some(c) = chars.next_if(|&c| c != ',') {
            if c == '"' {
                return Err("unexpected quote");
            }
            group.push(c);
        }
    }
    if chars.next() != Some(',') {
        return Err("expected comma after group");
    }
    let group = group.trim();
    if group.is_empty() {
        return Err("missing group");
    }
    let field: String = chars.collect();
    if field.contains(',') {
        return Err("extra column");
    }
    let score: f64 = field.trim().parse().map_err(|_| "invalid score")?;
    if !score.is_finite() {
        return Err("non-finite score");
    }
    Ok((group.to_owned(), score))
}

fn main() {
    let mut groups: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for (i, line) in CSV.lines().enumerate().skip(1) {
        match record(line) {
            Ok((name, score)) => groups.entry(name).or_default().push(score),
            Err(message) => println!("Line {}: {message}", i + 1),
        }
    }

    println!("Group            Mean   Median  Highest");
    for (group, mut scores) in groups {
        scores.sort_by(f64::total_cmp);
        let n = scores.len();
        let mean = scores.iter().sum::<f64>() / n as f64;
        let median = (scores[(n - 1) / 2] + scores[n / 2]) / 2.;
        let high = scores[n - 1];
        println!("{group:<14} {mean:6.2} {median:8.2} {high:8.2}");
    }
}
