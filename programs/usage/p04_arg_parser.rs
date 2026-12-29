use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fmt;

#[derive(Debug, Clone)]
struct ArgSpec {
    long: &'static str,
    short: Option<char>,
    takes_value: bool,
    default: Option<&'static str>,
}

#[derive(Debug)]
enum ParseError {
    UnknownOption(String),
    MissingValue(String),
    UnexpectedValue(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownOption(s) => write!(f, "unknown option '{s}'"),
            Self::MissingValue(s) => write!(f, "option '{s}' requires a value"),
            Self::UnexpectedValue(s) => write!(f, "flag '{s}' does not take a value"),
        }
    }
}

#[derive(Debug)]
struct ParsedArgs {
    flags: BTreeSet<String>,
    values: BTreeMap<String, String>,
    positionals: Vec<String>,
}

struct Parser {
    specs: Vec<ArgSpec>,
}

impl Parser {
    fn new(specs: Vec<ArgSpec>) -> Self {
        Self { specs }
    }

    fn find_long(&self, name: &str) -> Option<&ArgSpec> {
        self.specs.iter().find(|s| s.long == name)
    }

    fn find_short(&self, ch: char) -> Option<&ArgSpec> {
        self.specs.iter().find(|s| s.short == Some(ch))
    }

    fn parse(&self, raw: &[String]) -> Result<ParsedArgs, ParseError> {
        let mut flags = BTreeSet::new();
        let mut values = BTreeMap::new();
        let mut positionals = Vec::new();
        let mut rest_positional = false;

        let mut i = 0;
        while i < raw.len() {
            let tok = &raw[i];
            if rest_positional {
                positionals.push(tok.clone());
                i += 1;
                continue;
            }
            if tok == "--" {
                rest_positional = true;
                i += 1;
                continue;
            }
            if let Some(long_part) = tok.strip_prefix("--") {
                let (name, inline_val) = match long_part.split_once('=') {
                    Some((k, v)) => (k, Some(v)),
                    None => (long_part, None),
                };
                let spec = self
                    .find_long(name)
                    .ok_or_else(|| ParseError::UnknownOption(format!("--{name}")))?;
                if spec.takes_value {
                    let val = if let Some(v) = inline_val {
                        v.to_string()
                    } else {
                        i += 1;
                        raw.get(i)
                            .cloned()
                            .ok_or_else(|| ParseError::MissingValue(format!("--{name}")))?
                    };
                    values.insert(spec.long.to_string(), val);
                } else {
                    if inline_val.is_some() {
                        return Err(ParseError::UnexpectedValue(format!("--{name}")));
                    }
                    flags.insert(spec.long.to_string());
                }
            } else if let Some(short_part) = tok.strip_prefix('-')
                && !short_part.is_empty()
            {
                let mut chars = short_part.chars();
                while let Some(ch) = chars.next() {
                    let spec = self
                        .find_short(ch)
                        .ok_or_else(|| ParseError::UnknownOption(format!("-{ch}")))?;
                    if spec.takes_value {
                        let rem: String = chars.collect();
                        let val = if !rem.is_empty() {
                            rem
                        } else {
                            i += 1;
                            raw.get(i)
                                .cloned()
                                .ok_or_else(|| ParseError::MissingValue(format!("-{ch}")))?
                        };
                        values.insert(spec.long.to_string(), val);
                        break;
                    } else {
                        flags.insert(spec.long.to_string());
                    }
                }
            } else {
                positionals.push(tok.clone());
            }
            i += 1;
        }

        for spec in &self.specs {
            if let Some(def) = spec.default {
                values
                    .entry(spec.long.to_string())
                    .or_insert_with(|| def.to_string());
            }
        }
        Ok(ParsedArgs {
            flags,
            values,
            positionals,
        })
    }
}

fn main() {
    let parser = Parser::new(vec![
        ArgSpec { long: "verbose", short: Some('v'), takes_value: false, default: None },
        ArgSpec { long: "dry-run", short: Some('n'), takes_value: false, default: None },
        ArgSpec { long: "output", short: Some('o'), takes_value: true, default: Some("out.txt") },
        ArgSpec { long: "jobs", short: Some('j'), takes_value: true, default: Some("4") },
    ]);

    let cli: Vec<String> = env::args().skip(1).collect();
    let sample = if cli.is_empty() {
        vec![
            "-vn".to_string(),
            "--output=build.log".to_string(),
            "-j".to_string(),
            "8".to_string(),
            "input.rs".to_string(),
            "--".to_string(),
            "--literal-arg".to_string(),
        ]
    } else {
        cli
    };

    match parser.parse(&sample) {
        Ok(parsed) => {
            println!("flags: {:?}", parsed.flags);
            println!("values: {:?}", parsed.values);
            println!("positionals: {:?}", parsed.positionals);
        }
        Err(e) => {
            println!("parse error: {e}");
        }
    }
}
