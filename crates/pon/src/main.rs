//! The `pon` command. See docs/DESIGN.md.
mod client;
mod daemon;
mod engine;
mod exec;
mod place;
mod proto;
mod report;
mod sys;

use client::Options;
use exec::{Cmd, Request};
use std::time::{Duration, Instant};

const HELP: &str = r#"pon - a small Rust-like language that compiles in milliseconds

USAGE
  pon check FILE.pon            report errors
  pon run   FILE.pon            compile in memory and run `main`
  pon test  FILE.pon            run every #[test] function
  pon build FILE.pon [-o OUT]   write an executable (default: ./FILE without its extension)
  pon stop                      end the background process
  pon help | pon --version

OPTIONS
  --json             results on stdout, one JSON object per line
  --release          build and run only: optimize for speed; arithmetic wraps on overflow instead of
                     panicking, as with `rustc -O`
  --time             print how long each phase took to stderr
  --timeout SECONDS  test only: time limit for each test (default 10)
  --no-daemon        do everything in this process; same results, slower

EXIT CODES
  0 success   1 compile errors or failed tests   2 bad usage or internal error
  `run` returns the program's own code: 101 after a panic, 128+N if killed by signal N.

ERRORS go to stderr as text:
  error[CODE]: MESSAGE
   --> FILE:LINE:COLUMN
  With --json they go to stdout instead:
  {"type":"error","code":STR,"message":STR,"file":STR,"start":N,"end":N,"line":N,"column":N,
   "fix":null | {"description":STR,"start":N,"end":N,"replacement":STR}}
  start and end are byte offsets in the file, end excluded; line and column count from 1, columns
  in characters. To apply a fix, replace its bytes start..end with replacement. When applying
  several, go from the last to the first. start, end, line and column are null for errors
  outside the source, such as a missing file.

TESTS
  Each test runs in its own process and fails if it panics, crashes or exceeds the time limit.
  Tests that passed before and use nothing that changed since are skipped. With --json:
  {"type":"test","name":STR,"status":"passed"|"failed"|"timed-out","reason":STR|null,"file":STR,
   "line":N,"ms":N,"stdout":STR,"stderr":STR}
  {"type":"summary","passed":N,"failed":N,"skipped":N}

LANGUAGE
  Every Pon program is a valid Rust program with the same meaning, in one file. Supported:
  Items      functions of up to 8 parameters, `struct` with derives of Clone, Copy, Debug, PartialEq,
             `impl` with methods and associated functions, `const`, #[test]
  Types      all integers up to 64 bits, f64, bool, char, (), structs, arrays [T; N], String, Vec<T>,
             &'static str; as parameters also &T, &mut T, &str, &[T], &mut [T]
  Statements let, mut, assignment operators, if, while, loop, break with a value, continue, return,
             for over a..b, a..=b (with .rev() and .step_by(n)), arrays, v, &v, &mut v, and
             .iter() .iter_mut() .into_iter() .chars() .char_indices() .bytes() .lines() .split(p)
             .split_whitespace(); .enumerate() after any of these that stand in ( ) or end in ()
  Printing   println! print! eprintln! eprint! format! panic! assert! assert_eq! assert_ne! with {}
             and {:?}, names, width, fill, alignment, 0, +, #, precision, x X o b
  Vec        new with_capacity from push insert remove swap_remove truncate clear resize
             append extend_from_slice, vec![a, b], vec![v; n]
  Slices     len is_empty contains starts_with ends_with swap reverse sort sort_unstable fill
             copy_from_slice to_vec concat join, v[a..b]
  Text       String::new String::from to_string push push_str insert insert_str truncate clear + +=
             len is_empty contains starts_with ends_with trim trim_start trim_end repeat replace
             to_ascii_uppercase to_ascii_lowercase as_str as_bytes, s[a..b]
  char, u8   is_ascii_digit and the other is_ascii_ methods, to_ascii_uppercase, to_ascii_lowercase;
             char also is_alphabetic is_numeric is_alphanumeric is_whitespace len_utf8
  Numbers    wrapping_add wrapping_sub wrapping_mul; f64 also sqrt abs floor ceil trunc round powf
             sin cos tan atan2 exp ln log2 log10
  Other      .clone(), `as`, std::process::exit(code)
  References exist only as parameters, arguments and loop variables: not in variables, fields or
  results. Not supported yet: enum, match, Option, Result and what returns them (pop, get, find,
  parse), tuples, generics, traits, modules, closures and other iterators.

BACKGROUND PROCESS
  Started by the first command and keeps compiled functions in memory, so that only what changed
  is compiled again. Exits after 30 idle minutes. Pon writes nothing in your project except OUT.
  PON_SOCKET_DIR=DIR puts its socket in DIR, which must be yours alone (mode 700).
"#;

fn main() {
    let mut raw = std::env::args_os().skip(1);
    if raw.next().as_deref() == Some(std::ffi::OsStr::new("__standby")) && raw.next().is_none() {
        pon_link::standby_main();
    }
    let began = Instant::now();
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    // If our caller ignores it, exit codes of programs would be lost.
    sys::default_signal(sys::SIGCHLD);
    let json = args.iter().any(|a| a == "--json");
    std::panic::set_hook(Box::new(move |info| {
        let _ = client::fail(json, "internal-error", &format!("internal compiler error: {info}"), None);
        std::process::exit(2);
    }));
    let code = match args.first().map(|s| s.as_str()) {
        None => { eprint!("{HELP}"); 2 }
        Some("help" | "--help" | "-h") => { print_help(); 0 }
        Some("--version" | "-V") => { println!("pon {}", env!("CARGO_PKG_VERSION")); 0 }
        Some("__daemon") if args.len() == 3 => daemon::main(&args[1], &args[2]),
        Some("stop") if args.len() == 1 => client::stop(),
        Some(_) if args.iter().any(|a| a == "--help" || a == "-h") => { print_help(); 0 }
        Some(_) => match parse(&args) {
            Ok(o) => client::run(o, began),
            Err(e) => client::fail(json, "usage", &format!("{e}; see `pon help`"), None),
        },
    };
    std::process::exit(code);
}

fn print_help() {
    use std::io::Write;
    let _ = std::io::stdout().write_all(HELP.as_bytes());
}

fn parse(args: &[String]) -> Result<Options, String> {
    let cmd = match args[0].as_str() {
        "check" => Cmd::Check,
        "build" => Cmd::Build,
        "run" => Cmd::Run,
        "test" => Cmd::Test,
        "stop" => return Err("`pon stop` takes no arguments".into()),
        other => return Err(format!("unknown command `{other}`")),
    };
    let (mut json, mut time, mut release, mut no_daemon, mut out, mut file) = (false, false, false, false, None, None);
    let mut limit = Duration::from_secs(10);
    let mut rest = args[1..].iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--json" => json = true,
            "--time" => time = true,
            "--no-daemon" => no_daemon = true,
            "--release" if !matches!(cmd, Cmd::Build | Cmd::Run) => return Err("--release works only with `pon build` and `pon run`".into()),
            "--release" => release = true,
            "-o" if cmd != Cmd::Build => return Err("-o works only with `pon build`".into()),
            "-o" => out = Some(rest.next().filter(|p| !p.is_empty()).ok_or("-o needs a file name")?.into()),
            "--timeout" if cmd != Cmd::Test => return Err("--timeout works only with `pon test`".into()),
            "--timeout" => {
                let v = rest.next().ok_or("--timeout needs a number of seconds")?;
                limit = v.parse().ok().filter(|s| *s >= 0.001 && *s <= 86400.0).map(Duration::from_secs_f64)
                    .ok_or(format!("--timeout needs a number of seconds from 0.001 to 86400, not `{v}`"))?;
            }
            a if a.starts_with('-') => return Err(format!("unknown option `{a}`")),
            a if file.is_none() => file = Some(a.to_string()),
            a => return Err(format!("one file at a time: unexpected `{a}`")),
        }
    }
    let file = file.ok_or(format!("name a file: pon {} FILE.pon", args[0]))?;
    Ok(Options { req: Request { cmd, json, time, release, limit, file }, out, no_daemon })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(s: &str) -> Result<Options, String> { parse(&s.split(' ').map(String::from).collect::<Vec<_>>()) }

    #[test]
    fn arguments() {
        let o = p("build --json a.pon -o x --time --no-daemon").ok().unwrap();
        assert!(o.req.json && o.req.time && o.no_daemon && o.req.cmd == Cmd::Build && o.req.file == "a.pon");
        assert_eq!(o.out, Some("x".into()));
        assert!(!o.req.release && p("run a.pon --release").ok().unwrap().req.release);
        assert_eq!(p("test a.pon --timeout 0.5").ok().unwrap().req.limit, Duration::from_millis(500));
        for bad in ["run", "run a b", "run -x a", "build a -o", "run a -o x", "fly a", "test a --timeout", "test a --timeout 0",
            "test a --timeout NaN", "test a --timeout inf", "run a --timeout 1", "test a --release", "check a --release", "stop now"] {
            assert!(p(bad).is_err(), "{bad}");
        }
    }
}
