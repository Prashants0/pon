use std::env;
use std::io::{self, BufRead};

struct Options {
    ignore_case: bool,
    line_numbers: bool,
    invert: bool,
    count_only: bool,
    pattern: String,
}

impl Options {
    fn parse<I: Iterator<Item = String>>(mut args: I) -> Result<Self, String> {
        let _prog = args.next();
        let mut ignore_case = false;
        let mut line_numbers = false;
        let mut invert = false;
        let mut count_only = false;
        let mut pattern = None;

        for arg in args {
            if arg.starts_with('-') && arg.len() > 1 && pattern.is_none() {
                for ch in arg[1..].chars() {
                    match ch {
                        'i' => ignore_case = true,
                        'n' => line_numbers = true,
                        'v' => invert = true,
                        'c' => count_only = true,
                        _ => return Err(format!("unknown flag: -{ch}")),
                    }
                }
            } else if pattern.is_none() {
                pattern = Some(arg);
            } else {
                return Err(format!("unexpected extra argument: {arg}"));
            }
        }

        let Some(pattern) = pattern else {
            return Err("missing pattern".to_string());
        };
        Ok(Self {
            ignore_case,
            line_numbers,
            invert,
            count_only,
            pattern,
        })
    }

    fn matches(&self, line: &str) -> bool {
        let found = if self.ignore_case {
            line.to_lowercase().contains(&self.pattern.to_lowercase())
        } else {
            line.contains(&self.pattern)
        };
        if self.invert { !found } else { found }
    }
}

fn run(opts: &Options) -> io::Result<()> {
    let stdin = io::stdin();
    let mut matched = 0usize;
    let mut total = 0usize;

    for (idx, line_res) in stdin.lock().lines().enumerate() {
        let line = line_res?;
        total += 1;
        if opts.matches(&line) {
            matched += 1;
            if !opts.count_only {
                if opts.line_numbers {
                    println!("{}:{}", idx + 1, line);
                } else {
                    println!("{line}");
                }
            }
        }
    }

    if opts.count_only {
        println!("{matched}");
    } else {
        println!("-- matched {matched}/{total} --");
    }
    Ok(())
}

fn main() {
    let opts = match Options::parse(env::args()) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };
    if let Err(e) = run(&opts) {
        eprintln!("io error: {e}");
        std::process::exit(1);
    }
}
