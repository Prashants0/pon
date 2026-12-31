//! The `pon` command. See docs/DESIGN.md.
// Some of what both kinds of background processes share is used on Unix only.
#![cfg_attr(windows, allow(dead_code))]
#[cfg_attr(windows, path = "background_windows.rs")]
mod background;
mod client;
#[cfg_attr(windows, path = "daemon_windows.rs")]
mod daemon;
mod engine;
mod examples;
mod exec;
mod files;
mod manifest;
mod package;
#[cfg_attr(windows, path = "place_windows.rs")]
mod place;
mod proto;
mod remembered;
mod report;
#[cfg_attr(target_os = "linux", path = "sys_linux.rs")]
#[cfg_attr(windows, path = "sys_windows.rs")]
mod sys;
mod toml;

use client::Options;
use exec::{Cmd, Request};
use package::{Choice, Goal, Trouble};
use pon_ir::Platform;
use std::ffi::OsString;
use std::time::{Duration, Instant};

const HELP: &str = r#"pon - a small Rust-like language that compiles in milliseconds

USAGE
  pon check [FILE]            report errors
  pon run   [FILE] [-- ARGS]  compile in memory and run `main`
  pon test  [FILE]            run every #[test] function
  pon build [FILE] [-o OUT]   write an executable (default: ./FILE without its extension,
                              with .exe for Windows)
  pon stop                      end the background process
  pon help | pon --version

OPTIONS
  -p, --package NAME without FILE: this package of the workspace
  --bin NAME         without FILE: this program of the package
  --tests            check only, without FILE: also what is only for tests, and tests/*.rs
  --json             results on stdout, one JSON object per line
  --release          not for check: optimize for speed; arithmetic wraps on overflow instead of
                     panicking, as with `rustc -O`
  --target TRIPLE    build only: target triple (default: host)
  --time             print how long each phase took to stderr
  --timeout SECONDS  test only: time limit for each test (default 10)
  --no-daemon        do everything in this process; same results, slower

EXIT CODES
  0 success   1 compile errors or failed tests   2 bad usage, a wrong Cargo.toml or an internal error
  `test` without FILE returns 101 for failed tests, as cargo does.
  `run` returns the program's own code: 101 after a panic, 128+N if killed by signal N
  (on Windows, the number of the exception).

ERRORS go to stderr as text:
  error[CODE]: MESSAGE
   --> FILE:LINE:COLUMN
  With --json they go to stdout instead:
  {"type":"error","code":STR,"message":STR,"file":STR,"start":N,"end":N,"line":N,"column":N,
   "fix":null | {"description":STR,"start":N,"end":N,"replacement":STR}}
  A fix for another file than that of the error names it with "file":STR before its "start".
  start and end are byte offsets in the file, end excluded; line and column count from 1, columns
  in characters. To apply a fix, replace its bytes start..end with replacement. When applying
  several, go from the last to the first. start, end, line and column are null for errors
  outside the source, such as a missing file.

TESTS
  Each test runs in its own process and fails if it panics, crashes or exceeds the time limit.
  Tests that passed before are skipped if nothing changed since that they use, neither their attributes nor
  the limits of the system, and the time limit is not shorter. But not those that can reach files, variables,
  the clock or anything else outside of the program. Those with `#[ignore]` are not run.
  If the background process stops in the middle, there is an error with the code "interrupted" and no result.
  With --json:
  {"type":"test","name":STR,"status":"passed"|"failed"|"timed-out"|"ignored","reason":STR|null,"file":STR,
   "line":N,"ms":N,"stdout":STR,"stderr":STR}
  {"type":"summary","passed":N,"failed":N,"skipped":N,"ignored":N}

PACKAGES
  Without FILE, the package around the current folder is meant, as its Cargo.toml and the usual places of
  files say: src/lib.rs, src/main.rs, src/bin/*.rs, tests/*.rs, examples/*.rs. `check` looks at its library
  and programs. `test` runs the tests in them and in tests/ (each with a summary of its own), and looks
  whether the examples are right. `run` takes one program. `build` makes all, as target/pon/debug/NAME or
  target/pon/release/NAME. Examples in doc comments are not run; `test` says how many there are, with --json
  as {"type":"note","message":STR}. Workspaces, features and dependencies with a `path` work as in cargo;
  Pon does not download packages. A key that is not supported is an error.

LANGUAGE
  Every Pon program is a valid Rust program (edition 2024) with the same meaning.
  FILE is its first file; `mod name;` in it reads name.rs, name/mod.rs, or the same with .pon.
  Write plain Rust with the standard library: structs, enums, generics, traits, closures, modules,
  collections, iterators, text, input and output, Rc and RefCell, all integer types
  including 128-bit, f32 and f64.
  Not supported: async, unsafe, procedural macros, crates from crates.io. The error for
  what is missing has the code `unsupported` and names it.

BACKGROUND PROCESS
  Started by the first command and keeps compiled functions in memory, so that only what changed
  is compiled again. Exits after 30 idle minutes. Pon writes nothing in your project except OUT.
  PON_SOCKET_DIR=DIR puts its socket in DIR, which must be yours alone (mode 700).
  On Windows, every DIR only has a background process of its own. End it with `pon stop` before
  you replace or remove pon.exe, which Windows refuses while it runs.
"#;

static PRE_LIB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/pre_lib.bin"));

pub(crate) fn install_pre() {
    if !PRE_LIB.is_empty() { pon_front::pre::install(PRE_LIB, env!("PON_PRE_VERSION").parse().unwrap()); }
}

/// On Windows, the first thread has less room than elsewhere.
#[cfg(windows)]
fn main() {
    let work = std::thread::Builder::new().stack_size(8 << 20).spawn(pon).expect("a thread");
    let _ = work.join();
    std::process::exit(2);
}
#[cfg(unix)]
fn main() { pon() }

fn pon() {
    // Only the CI release builds link the generator. Run it before installing
    // the host library, so each target is built entirely from live sources.
    if option_env!("PON_PRE_HASHES").is_some() && std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("__pre_hashes")) {
        print!("{}", pon_front::pre::library_hashes(PRE_LIB).expect("generate all target libraries"));
        std::process::exit(0);
    }
    #[cfg(unix)]
    let mut raw = std::env::args_os().skip(1);
    #[cfg(unix)]
    let mode = raw.next();
    #[cfg(target_os = "macos")]
    if mode.as_deref() == Some(std::ffi::OsStr::new("__image")) {
        let fd = raw.next().and_then(|s| s.to_str()?.parse().ok()).unwrap_or(-1);
        let Some(micros) = raw.next().and_then(|s| s.to_str()?.parse().ok()) else { std::process::exit(126) };
        sys::alarm_micros(micros);
        pon_link::Image::run_fresh(fd);
    }
    #[cfg(unix)]
    if mode.as_deref() == Some(std::ffi::OsStr::new("__standby")) && raw.next().is_none() {
        pon_link::standby_main();
    }
    if std::env::var_os("PON_TEST_UNWIND").as_deref() == Some(std::ffi::OsStr::new("1")) {
        pon_ir::enable_cleanup();
    }
    install_pre();
    let began = Instant::now();
    let raw_args: Vec<OsString> = std::env::args_os().skip(1).collect();
    // Good for finding our own words, but not for names of files.
    let args: Vec<String> = raw_args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
    // If our caller ignores it, exit codes of programs would be lost.
    #[cfg(unix)]
    sys::default_signal(sys::SIGCHLD);
    let Parsed { json, own, options } = parse(&raw_args);
    std::panic::set_hook(Box::new(move |info| {
        let _ = client::fail(json, "internal-error", &format!("internal compiler error: {info}"), None);
        #[cfg(windows)]
        pon_link::clean();
        std::process::exit(2);
    }));
    let code = match args.first().map(|s| s.as_str()) {
        None => { eprint!("{HELP}"); 2 }
        Some("help" | "--help" | "-h") => { print_help(); 0 }
        Some("--version" | "-V") => { println!("pon {}", env!("CARGO_PKG_VERSION")); 0 }
        Some("__daemon") if args.len() == 3 => daemon::main(&args[1], &args[2]),
        Some("stop") if args.len() == 1 => background::stop(),
        Some(_) if args[..own].iter().any(|a| a == "--help" || a == "-h") => { print_help(); 0 }
        Some(_) => match options {
            Ok(o) => client::run(o, began),
            Err(Wrong::Usage(e)) => client::fail(json, "usage", &format!("{e}; see `pon help`"), None),
            Err(Wrong::Package(t)) => client::trouble(json, &t),
        },
    };
    #[cfg(windows)]
    pon_link::clean();
    std::process::exit(code);
}

fn print_help() {
    use std::io::Write;
    let _ = std::io::stdout().write_all(HELP.as_bytes());
}

/// What we must understand. Another file could have the name that is left if the rest is dropped.
fn text(a: &OsString) -> Result<&str, String> {
    a.to_str().ok_or_else(|| format!("`{}` is not valid Unicode", a.to_string_lossy()))
}

/// Whether --json is there and how many words are for us, not for the program, is known even if others are wrong.
struct Parsed { json: bool, own: usize, options: Result<Options, Wrong> }
/// Why nothing can be done: the words, or the `Cargo.toml`.
enum Wrong { Usage(String), Package(Box<Trouble>) }
impl From<Box<Trouble>> for Wrong { fn from(t: Box<Trouble>) -> Self { Wrong::Package(t) } }

fn command(name: &OsString) -> Result<Cmd, String> {
    Ok(match text(name)? {
        "check" => Cmd::Check,
        "build" => Cmd::Build,
        "run" => Cmd::Run,
        "test" => Cmd::Test,
        "stop" => return Err("`pon stop` takes no arguments".into()),
        other => return Err(format!("unknown command `{other}`")),
    })
}

fn parse(args: &[OsString]) -> Parsed {
    let Some(name) = args.first() else { return Parsed { json: false, own: 0, options: Err(Wrong::Usage("name a command".into())) } };
    // The first mistake counts, but the rest is read all the same.
    let (cmd, mut wrong) = match command(name) { Ok(c) => (c, None), Err(e) => (Cmd::Check, Some(e)) };
    let (mut json, mut time, mut release, mut no_daemon, mut out, mut file) = (false, false, false, false, None, None);
    let mut target = Platform::host();
    let (mut choice, mut tests) = (Choice::default(), false);
    let mut limit = Duration::from_secs(10);
    let mut rest = args[1..].iter();
    let mut process = vec![];
    let mut own = args.len();
    while let Some(a) = rest.next() {
        if cmd == Cmd::Run && a == "--" {
            own = args.len() - rest.len() - 1;
            break;
        }
        // What follows such a word belongs to it, whatever it looks like.
        let value = if a == "-o" || a == "--target" || a == "--timeout" || a == "-p" || a == "--package" || a == "--bin" { rest.next() } else { None };
        let filled = || value.filter(|p| !p.is_empty());
        let mut word = || -> Result<(), String> { match text(a)? {
            "--json" => json = true,
            "--time" => time = true,
            "--no-daemon" => no_daemon = true,
            "--release" if cmd == Cmd::Check => return Err("--release works only with `pon build`, `pon run` and `pon test`".into()),
            "--release" => release = true,
            "-o" if cmd != Cmd::Build => return Err("-o works only with `pon build`".into()),
            "-o" => out = Some(filled().ok_or("-o needs a file name")?.into()),
            "--target" if cmd != Cmd::Build => return Err("--target works only with `pon build`".into()),
            "--target" => {
                let v = text(filled().ok_or("--target needs a target triple")?)?;
                target = Platform::parse(v)?;
            }
            "--timeout" if cmd != Cmd::Test => return Err("--timeout works only with `pon test`".into()),
            "--timeout" => {
                let v = text(value.ok_or("--timeout needs a number of seconds")?)?;
                limit = v.parse().ok().filter(|s| *s >= 0.001 && *s <= 86400.0).map(Duration::from_secs_f64)
                    .ok_or(format!("--timeout needs a number of seconds from 0.001 to 86400, not `{v}`"))?;
            }
            "-p" | "--package" => choice.package = Some(text(filled().ok_or("-p needs the name of a package")?)?.into()),
            "--bin" => choice.bin = Some(text(filled().ok_or("--bin needs the name of a program")?)?.into()),
            "--tests" if cmd != Cmd::Check => return Err("--tests works only with `pon check`".into()),
            "--tests" => tests = true,
            a if a.starts_with('-') => return Err(format!("unknown option `{a}`")),
            a if file.is_none() => file = Some(a.to_string()),
            a => return Err(format!("unexpected `{a}`: name only the first file of a program, which finds the others with `mod name;`")),
        } Ok(()) };
        if let Err(e) = word() { wrong.get_or_insert(e); }
        // It is a file all the same, so a `--` after it ends what is for us.
        if file.is_none() && a.to_str().is_none() { file = Some(String::new()); }
    }
    if wrong.is_none() && file.is_some() && (tests || choice != Choice::default()) { wrong = Some("-p, --bin and --tests are about a package, so they need no FILE".into()) }
    if let Some(e) = wrong { return Parsed { json, own, options: Err(Wrong::Usage(e)) } }
    let mut goals: Vec<Goal> = vec![];
    let file = match file {
        Some(file) => file,
        None => {
            let found = match cmd { Cmd::Check if !tests => package::everything(&choice), Cmd::Check | Cmd::Test => package::tests(&choice, tests), Cmd::Build => package::builds(&choice, out.is_some()), Cmd::Run => package::program(&choice).map(|g| vec![g]) };
            match found { Ok(g) => goals = g, Err(e) => return Parsed { json, own, options: Err(e.into()) } }
            // The first argument of a program is its own path, and this is what `build` would make.
            if cmd == Cmd::Run { client::usual_output(&goals[0], release, target).to_string_lossy().into_owned() } else { String::new() }
        }
    };
    #[cfg(windows)]
    if cmd == Cmd::Run {
        use std::os::windows::ffi::OsStrExt;
        // The command line of the program, whose first word is the file.
        let mut line: Vec<u16> = vec![];
        quote(&mut line, file.encode_utf16(), true);
        for a in rest {
            line.push(b' ' as u16);
            quote(&mut line, a.encode_wide(), a.is_empty() || a.encode_wide().any(|c| c == b' ' as u16 || c == b'\t' as u16));
        }
        process.extend(line.iter().flat_map(|c| c.to_le_bytes()));
    }
    #[cfg(unix)]
    if matches!(cmd, Cmd::Run | Cmd::Test) {
        use std::os::unix::ffi::OsStrExt;
        // NUL-terminated arguments, then NAME=value entries. Keep arbitrary Unix bytes.
        process.extend(file.as_bytes());
        process.push(0);
        for a in rest {
            process.extend(a.as_bytes());
            process.push(0);
        }
        process.push(0);
        // The extra terminator marks the boundary, whose offset also preserves empty arguments.
        let split = process.len() as u32;
        for (k, v) in std::env::vars_os() {
            process.extend(k.as_bytes());
            process.push(b'=');
            process.extend(v.as_bytes());
            process.push(0);
        }
        process.extend(sys::current_umask().to_le_bytes());
        process.extend(split.to_le_bytes());
        pon_link::append_limits(&mut process);
    }
    no_daemon |= pon_ir::cleanup();
    let req = Request { process, variables: None, cmd, json, time, release, target, limit, file, crates: Default::default() };
    Parsed { json, own, options: Ok(Options { req, out, no_daemon, goals, quiet: false }) }
}

/// One argument in a command line, so that a program gets it as it is.
#[cfg(any(windows, test))]
fn quote(line: &mut Vec<u16>, arg: impl Iterator<Item = u16>, quotes: bool) {
    let (quote, slash) = (b'"' as u16, b'\\' as u16);
    if quotes { line.push(quote); }
    // Backslashes stand for themselves, unless a quote follows.
    let mut slashes = 0;
    for c in arg {
        if c == quote { line.extend(std::iter::repeat_n(slash, slashes + 1)); }
        slashes = if c == slash { slashes + 1 } else { 0 };
        line.push(c);
    }
    if quotes {
        line.extend(std::iter::repeat_n(slash, slashes));
        line.push(quote);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn all(s: &str) -> Parsed { parse(&s.split(' ').map(OsString::from).collect::<Vec<_>>()) }
    fn p(s: &str) -> Result<Options, String> { all(s).options.map_err(|e| match e { Wrong::Usage(e) => e, Wrong::Package(t) => t.message }) }

    #[test]
    fn quotes() {
        for (arg, quotes, want) in [("a", false, "a"), ("", true, "\"\""), ("a b", true, "\"a b\""), (r"a\", false, r"a\"), (r"a b\", true, r#""a b\\""#), (r#"a\"b"#, false, r#"a\\\"b"#), (r"a\b", true, r#""a\b""#)] {
            let mut line = vec![];
            quote(&mut line, arg.encode_utf16(), quotes);
            assert_eq!(String::from_utf16(&line).unwrap(), want);
        }
    }

    #[test]
    fn arguments() {
        let o = p("build --json a.pon -o x --time --no-daemon").ok().unwrap();
        assert!(o.req.json && o.req.time && o.no_daemon && o.req.cmd == Cmd::Build && o.req.file == "a.pon");
        assert_eq!(o.out, Some("x".into()));
        assert!(!o.req.release && p("run a.pon --release").ok().unwrap().req.release && p("test a.pon --release").ok().unwrap().req.release);
        assert_eq!(p("test a.pon --timeout 0.5").ok().unwrap().req.limit, Duration::from_millis(500));
        assert_eq!(p("build a.pon --target x86_64-apple-darwin").ok().unwrap().req.target, Platform::MacX64);
        for bad in ["run", "run a b", "run -x a", "build a -o", "run a -o x", "fly a", "test a --timeout", "test a --timeout 0",
            "test a --timeout NaN", "test a --timeout inf", "run a --timeout 1", "check a --release", "stop now",
            "run a -p b", "check a --bin b", "test -p", "build --bin", "build a --target", "build a --target bogus", "run a --target aarch64-apple-darwin"] {
            assert!(p(bad).is_err(), "{bad}");
        }
        // The first mistake is reported, in the way that is asked for anywhere.
        assert_eq!(p("build -x a -y").err().unwrap(), "unknown option `-x`");
        for (args, json, own) in [("fly a --json", true, 3), ("build -x -o -- --json", true, 5), ("build -o --json", false, 3), ("run a -- --json", false, 2),
            ("run -- --json a", false, 1), ("run -o -- --json a", true, 5), ("check a -- --json", true, 4), ("run --json a b -- --help", true, 4)] {
            let r = all(args);
            assert_eq!((r.json, r.own), (json, own), "{args}");
        }
    }
}
