//! Programs that must be accepted, run in the IR interpreter, and compared
//! with what a rustc debug build prints.
mod common;
use common::*;

/// Whole programs, separated by lines starting with `//#`.
const PROGRAMS: [&str; 2] = [include_str!("programs.txt"), include_str!("choices.txt")];
/// Bodies of `main`, one per line, run after a few helper functions.
const BODIES: &str = include_str!("bodies.txt");
/// The same in sections that each begin with their own items.
const LINES: [&str; 2] = [include_str!("lines.txt"), include_str!("choice_lines.txt")];

fn sources() -> Vec<String> {
    let whole = PROGRAMS.iter().flat_map(|p| p.split("//#").skip(1)).map(|p| p.split_once('\n').unwrap().1.to_string());
    let bodies = BODIES.lines().filter(|l| !l.trim().is_empty() && !l.starts_with("//"));
    let crlf = "fn main() {\r\n  println!(\"a\r\nb\\\r\n  c\");\r\n  let x = 2147483647;\r\n  let y = x + 1;\r\n}\r\n";
    let lines = LINES.iter().flat_map(|l| l.split("//#").skip(1)).flat_map(|section| {
        let item = |l: &&str| ["fn ", "struct ", "enum ", "#[", "impl ", "const "].iter().any(|p| l.starts_with(p));
        let (items, bodies): (Vec<&str>, Vec<&str>) = section.lines().skip(1).partition(item);
        let items = items.join("\n");
        bodies.into_iter().map(move |b| format!("{items}\nfn main() {{ {b} }}"))
    });
    whole.chain([crlf.to_string()]).chain(bodies.map(|b| format!("{HELPERS}fn main() {{ {} }}", b.replace("\\N", "\n")))).chain(lines)
        // Many of them are about what fails when it runs, also where that is plain to see.
        .map(|mut s| {
            let main = if s.starts_with("fn main()") { Some(0) } else { s.find("\nfn main()").map(|i| i + 1) };
            if let Some(at) = main { s.insert_str(at, "#[allow(arithmetic_overflow, unconditional_panic)] ") }
            s
        }).collect()
}

fn run_ours(src: &str) -> (String, End) {
    let p = compile(src).unwrap_or_else(|d| panic!("rejected: {d:#?}\n{src}"));
    run(&p, "main", 50_000_000)
}

#[test]
fn programs_behave_as_with_rustc() {
    let srcs = sources();
    assert!(srcs.len() > 100);
    let rejected: Vec<_> = srcs.iter().filter_map(|s| Some(format!("{s}\n{:?}", compile(s).err()?))).collect();
    assert!(rejected.is_empty(), "{}", rejected.join("\n"));
    let ours: Vec<_> = srcs.iter().map(|s| run_ours(s)).collect();
    if !have_rustc() { return }
    let theirs = rustc_run_all(&srcs, &temp_dir("programs"));
    let mut wrong = 0;
    for ((src, ours), theirs) in srcs.iter().zip(&ours).zip(&theirs) {
        if ours.0 != theirs.0 || !same_end(&ours.1, &theirs.1) {
            eprintln!("{src}\n  ours:  {ours:?}\n  rustc: {theirs:?}");
            wrong += 1;
        }
    }
    assert_eq!(wrong, 0);
}

#[test]
fn literal_results() {
    // Independent of rustc being installed.
    let p = |b: &str| run_ours(&format!("{HELPERS}fn main() {{ {b} }}"));
    assert_eq!(p("println!(\"{}\", 1 + 2 * 3);"), ("7\n".into(), End::Done));
    assert_eq!(p("println!(\"{}\", -7 / 2 % 5);"), ("-3\n".into(), End::Done));
    assert_eq!(p("print!(\"a\"); let x = big() + 1;").1, End::Panic(1 + HELPERS.matches('\n').count() as u32, 34, "attempt to add with overflow".into()));
    // Tovi always orders -0.0 < +0.0 for float min/max on every architecture.
    assert_eq!(p("println!(\"{:?} {:?} {:?} {:?}\", (-0.0f64).min(0.0), 0.0f64.min(-0.0), (-0.0f64).max(0.0), 0.0f64.max(-0.0));"), ("-0.0 -0.0 0.0 0.0\n".into(), End::Done));
    assert_eq!(p("println!(\"{:?} {:?} {:?} {:?}\", (-0.0f32).min(0.0), 0.0f32.min(-0.0), (-0.0f32).max(0.0), 0.0f32.max(-0.0));"), ("-0.0 -0.0 0.0 0.0\n".into(), End::Done));
}
