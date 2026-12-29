use std::env;
use std::io::{self, BufRead};

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(ch);
            }
        } else {
            match ch {
                ',' => {
                    fields.push(std::mem::take(&mut cur));
                }
                '"' if cur.is_empty() => {
                    in_quotes = true;
                }
                _ => cur.push(ch),
            }
        }
    }
    fields.push(cur);
    fields
}

fn format_csv_field(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut cols: Vec<usize> = vec![0, 1];
    let mut filter_col: Option<(usize, String)> = None;
    let mut sort_col: Option<usize> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--cols" => {
                i += 1;
                cols = args[i]
                    .split(',')
                    .map(|s| s.parse::<usize>().expect("bad col"))
                    .collect();
            }
            "--where" => {
                i += 1;
                let (c, v) = args[i].split_once('=').expect("expected col=val");
                filter_col = Some((c.parse().expect("bad col"), v.to_string()));
            }
            "--sort" => {
                i += 1;
                sort_col = Some(args[i].parse().expect("bad sort col"));
            }
            other => panic!("unknown arg: {other}"),
        }
        i += 1;
    }

    let stdin = io::stdin();
    let mut lines = stdin.lock().lines().map(|l| l.expect("io error"));
    let Some(header_line) = lines.next() else {
        return;
    };
    let header = parse_csv_line(&header_line);
    let mut rows: Vec<Vec<String>> = lines
        .filter(|l| !l.trim().is_empty())
        .map(|l| parse_csv_line(&l))
        .filter(|r| {
            if let Some((fc, ref val)) = filter_col {
                r.get(fc).map(|s| s == val).unwrap_or(false)
            } else {
                true
            }
        })
        .collect();

    if let Some(sc) = sort_col {
        rows.sort_by(|a, b| {
            let ka = a.get(sc).map(String::as_str).unwrap_or("");
            let kb = b.get(sc).map(String::as_str).unwrap_or("");
            ka.cmp(kb)
        });
    }

    let project = |row: &[String]| -> String {
        cols.iter()
            .map(|&c| format_csv_field(row.get(c).map(String::as_str).unwrap_or("")))
            .collect::<Vec<_>>()
            .join(",")
    };

    println!("{}", project(&header));
    for row in &rows {
        println!("{}", project(row));
    }
}
