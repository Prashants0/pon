// A command line reader in a library of its own (`cli`), and a tool that uses it for several example calls.
mod cli;

use cli::{ArgError, Command, Matches, Spec};

fn tool() -> Command {
    Command::new("pack", "bundles files into an archive")
        .flag(Spec::switch("verbose", 'v', "say what is done"))
        .flag(Spec::switch("dry-run", 'n', "change nothing"))
        .flag(Spec::value("output", 'o', "FILE", "where the archive goes").default("out.pack"))
        .flag(Spec::value("level", 'l', "N", "compression from 0 to 9").default("6"))
        .flag(Spec::value("exclude", 'x', "PATTERN", "leave these out").many())
        .flag(Spec::value("jobs", 'j', "N", "how many at once"))
        .positional("INPUT", true)
}

#[derive(Debug)]
struct Plan {
    inputs: Vec<String>,
    output: String,
    level: u8,
    jobs: Option<usize>,
    excludes: Vec<String>,
    verbose: bool,
    dry_run: bool,
}

fn plan(m: &Matches) -> Result<Plan, ArgError> {
    let level: u8 = m.parsed("level")?.unwrap_or(6);
    if level > 9 {
        return Err(ArgError::Invalid { name: "level".into(), value: level.to_string(), reason: "must be 0 to 9".into() });
    }
    Ok(Plan {
        inputs: m.positionals().to_vec(),
        output: m.value("output").unwrap_or_default().to_string(),
        level,
        jobs: m.parsed("jobs")?,
        excludes: m.values("exclude").map(str::to_string).collect(),
        verbose: m.is_set("verbose"),
        dry_run: m.is_set("dry-run"),
    })
}

fn main() {
    let command = tool();
    print!("{}", command.help());
    let calls: [&[&str]; 14] = [
        &["a.txt", "b.txt"],
        &["-v", "--output", "x.pack", "src", "-l", "9"],
        &["-vn", "-o=y.pack", "--exclude=*.tmp", "-x", "target", "docs", "--jobs=4"],
        &["--level=3", "--", "-odd-name", "--verbose"],
        &["-l"],
        &["--colour", "a"],
        &["-vq", "a"],
        &[],
        &["a", "--level", "many"],
        &["a", "-l", "12"],
        &["a", "--verbose=yes"],
        &["a", "-j", "-1"],
        &["--output", "one", "--output", "two", "a"],
        &["--help"],
    ];
    for args in calls {
        println!("$ pack {}", args.join(" "));
        match command.parse(args.iter().copied()).and_then(|m| plan(&m)) {
            Ok(p) => println!("  {p:?}"),
            Err(ArgError::HelpWanted) => println!("  (the help would be shown)"),
            Err(e) => println!("  error: {e}"),
        }
    }
}
