//! `garbage`: broken and lightly damaged programs. Tovi must answer 0 or 1, quickly.
//! rustc then confirms the answer: nothing it refuses may be accepted.
use crate::fuzz::{Kind, Mode, case_seed, differ, tovi_run};
use crate::gen_ as generate;
use crate::table::{self, messages};
use crate::util::*;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct Options {
    pub seed: u64,
    pub cases: usize,
    pub jobs: usize,
    pub judge: bool,
    pub shrink_secs: u64,
    pub stop_after: usize,
}

const TOKENS: &[&str] = &[
    "fn", "let", "mut", "if", "else", "while", "loop", "break", "continue", "return", "as", "true", "false", "pub", "i32", "u32", "i64", "u64", "usize", "bool", "()",
    "(", ")", "{", "}", "[", "]", ",", ";", ":", "::", "->", "=>", "=", "==", "!=", "<", "<=", "<<", "<<=", ">", ">=", ">>", ">>=", "+", "+=", "-", "-=", "*", "/", "%",
    "&", "&&", "&=", "|", "||", "|=", "^", "!", "?", ".", "..", "#", "$", "@", "'a", "'", "\"", "0", "1u64", "-1", "0x", "main", "struct", "println!", "\"{}\"", "_", "x",
    "impl", "self", "Self", "&mut", "&self", "for", "in", "..=", "const", "f32", "f64", "u8", "i8", "i16", "u16", "isize", "1.5", "2.", "1e3", "#[derive(Clone, Copy)]", "Debug", ".len()", ".clone()", "[0]",
    "0.1.2", "'a'", "1..2", "String", "Vec", "char", "str", "&str", "&'static str", "Vec<i32>", "vec![]", "vec![1, 2]", "String::new()", "format!(\"{}\", 1)", ".push(1)", ".push('a')", ".remove(0)", ".chars()", ".iter()",
    ".iter_mut()", ".enumerate()", ".to_string()", ".as_str()", "[1..]", "[..1]", "&", "\"é\"", "'é'", "{:?}", "{:>5}", "{:.2}", "{:#x}", ".rev()", ".step_by(2)", ".trim()", "b'a'",
];
const RAW: [&[u8]; 18] = [
    b"\0", b"\xff", b"\xc3", b"\xe2\x80\xae", b"\r", b"\x0c", b"/*", b"*/", b"//", b"\"", b"\\", b"'", b"\xef\xbb\xbf", b"{{", b"}", b"r#\"", b"\xf0\x9f\x8e\x89", b"\xe2\x80\x8b",
];

/// Split into words, numbers, strings, spaces and symbols; joining gives the text back.
fn tokens(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let c: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < c.len() {
        let start = i;
        let word = |c: char| c.is_alphanumeric() || c == '_';
        if word(c[i]) {
            while i < c.len() && word(c[i]) {
                i += 1;
            }
        } else if c[i].is_whitespace() {
            while i < c.len() && c[i].is_whitespace() {
                i += 1;
            }
        } else if c[i] == '"' {
            i += 1;
            while i < c.len() && c[i] != '"' {
                i += 1 + (c[i] == '\\') as usize;
            }
            i = (i + 1).min(c.len());
        } else {
            let two: String = c[i..(i + 2).min(c.len())].iter().collect();
            i += if ["->", "==", "!=", "<=", ">=", "<<", ">>", "&&", "||", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "//", "/*", "*/"].contains(&two.as_str()) { 2 } else { 1 };
        }
        out.push(c[start..i].iter().collect());
    }
    out
}

/// One small change to the tokens, the kind that leaves a nearly valid program.
fn nudge(r: &mut Rng, t: &mut Vec<String>) {
    let solid: Vec<usize> = (0..t.len()).filter(|&i| !t[i].trim().is_empty()).collect();
    if solid.is_empty() {
        return;
    }
    // Losing a `mut` is the classic slip that only the checker can notice.
    let muts: Vec<usize> = solid.iter().copied().filter(|&i| t[i] == "mut").collect();
    if r.chance(12) && !muts.is_empty() {
        t.remove(*r.pick(&muts));
        return;
    }
    let i = *r.pick(&solid);
    let j = *r.pick(&solid);
    match r.below(8) {
        0 | 1 => {
            t.remove(i);
        }
        2 => t.insert(i, format!(" {} ", t[i])),
        3 => t.swap(i, j),
        4 | 5 => {
            // Replace by something of the same sort: a type by a type, a name by a name.
            let sort = |s: &str| match s {
                "i8" | "u8" | "i16" | "u16" | "i32" | "u32" | "i64" | "u64" | "isize" | "usize" | "f32" | "f64" | "bool" => 0,
                "break" | "continue" | "return" | "loop" | "while" | "if" => 1,
                _ if s.starts_with(|c: char| c.is_ascii_digit()) => 2,
                _ if s.starts_with(|c: char| c.is_alphabetic() || c == '_') => 3,
                "{" | "}" | "(" | ")" | "," | ";" => 5,
                _ => 4,
            };
            let same: Vec<usize> = solid.iter().copied().filter(|&k| sort(&t[k]) == sort(&t[i]) && t[k] != t[i]).collect();
            if !same.is_empty() {
                t[i] = t[*r.pick(&same)].clone();
            }
        }
        6 => t.insert(i, format!(" {} ", r.pick(TOKENS))),
        _ => t[i] = format!(" {} ", r.pick(TOKENS)),
    }
}

/// Text that is hard to digest rather than wrong: deep nesting and very long tokens.
fn extreme(r: &mut Rng) -> String {
    let n = [200, 2_000, 20_000, 200_000][r.below(4)];
    let body = match r.below(34) {
        0 => format!("let x = {}1{};", "(".repeat(n), ")".repeat(n)),
        1 => format!("let x = {}1;", "(".repeat(n)),
        2 => format!("{}{}", "{".repeat(n), "}".repeat(n)),
        3 => format!("let x = {}1;", "-".repeat(n)),
        4 => format!("let x = {}true;", "!".repeat(n)),
        5 => format!("let x = 1{};", " + 1".repeat(n)),
        6 => format!("let x = {};", "9".repeat(n)),
        7 => format!("let x = {};", "x".repeat(n)),
        8 => format!("{}{}", "/*".repeat(n), "*/".repeat(n)),
        9 => format!("{}{{ }}", "if true { } else ".repeat(n)),
        10 => format!("let x = {}1{};", "if true { ".repeat(n), " } else { 2 }".repeat(n)),
        11 => format!("let x = 1u32{};", ".wrapping_add(1)".repeat(n)),
        12 => format!("let x = 1{};", " as i64 as i32".repeat(n)),
        // rustc takes many seconds for more of these two.
        13 => format!("println!(\"{}\");", "{}".repeat(n.min(3000))),
        14 => "let x = 1; ".repeat(n.min(5000)),
        15 => format!("let x = {}1{};", "[".repeat(n), "]".repeat(n)),
        16 => format!("let x: {}i32{} = 1;", "[".repeat(n), "; 1]".repeat(n)),
        17 => format!("let x = [{}];", "1, ".repeat(n)),
        18 => format!("let x = [0; {n}{n}{n}];"),
        19 => format!("let x = [0; {n}]; println!(\"{{}}\", x[0]);"),
        20 => format!("let x = a{};", ".b".repeat(n)),
        21 => format!("let x = a{};", "[0]".repeat(n)),
        22 => format!("let x = {}.{}e-{n};", "1".repeat(n), "3".repeat(n)),
        23 => format!("{}{}", "for i in 0..2 { ".repeat(n), "}".repeat(n)),
        25 => format!("let x: {}i32{} = Vec::new();", "Vec<".repeat(n), ">".repeat(n)),
        26 => format!("let x = {}1{};", "vec![".repeat(n), "]".repeat(n)),
        27 => format!("let x = \"{}\"; println!(\"{{}}\", x.len());", "é".repeat(n)),
        28 => format!("println!(\"{{:{n}}}\", 1); println!(\"{{:.{n}}}\", 1.5);"),
        29 => format!("let x = String::new(){};", " + \"a\"".repeat(n)),
        30 => format!("let x = \"a\"{};", ".trim()".repeat(n)),
        31 => format!("let mut v = Vec::new(); {}", "v.push(1); ".repeat(n.min(5000))),
        32 => format!("let v = vec![1]; {}{}", "for i in &v { ".repeat(n.min(2000)), "}".repeat(n.min(2000))),
        24 => return format!("struct S0 {{ a: i32 }}\n{}fn main() {{ }}\n", (1..n.min(20_000)).map(|i| format!("struct S{i} {{ a: S{}, b: S{} }}\n", i - 1, i - 1)).collect::<String>()),
        _ => format!("{}{}", "while true { loop { ".repeat(n), "break; } }".repeat(n)),
    };
    if r.chance(10) { body } else { format!("fn main() {{ {body} }}\n") }
}

fn damaged(r: &mut Rng, pool: &[String]) -> (Vec<u8>, bool) {
    if r.chance(4) {
        return (extreme(r).into_bytes(), true);
    }
    let text = if r.chance(50) {
        let functions = 1 + r.below(3);
        let (p, _) = generate::program(r, functions, 0);
        p.text(0)
    } else {
        r.pick(pool).clone()
    };
    if r.chance(72) {
        let mut t = tokens(&text);
        for _ in 0..if r.chance(75) { 1 } else { 2 + r.below(4) } {
            nudge(r, &mut t);
        }
        return (t.concat().into_bytes(), false);
    }
    let mut b = text.into_bytes();
    for _ in 0..1 + r.below(3) {
        let i = r.below(b.len() + 1);
        let j = (i + r.below(40)).min(b.len());
        match r.below(6) {
            0 => b.truncate(i),
            1 => drop(b.drain(i..j)),
            2 => drop(b.splice(i..i, r.pick(&RAW).iter().copied())),
            3 => b.insert(i, r.next() as u8),
            4 => {
                let part = b[i..j].to_vec();
                let k = r.below(b.len() + 1);
                drop(b.splice(k..k, part));
            }
            _ => drop(b.drain(..i)),
        }
    }
    (b, false)
}

/// What is wrong with Tovi's answer to this text, if anything.
fn wrong(t: &Tools, text: &[u8], judge: bool) -> Option<(&'static str, String)> {
    let file = t.fresh("tovi");
    write(&file, text);
    let r = wrong_file(t, &file, judge);
    let _ = std::fs::remove_file(&file);
    r
}
fn wrong_file(t: &Tools, file: &std::path::Path, judge: bool) -> Option<(&'static str, String)> {
    let o = t.tovi(&["check", "--no-daemon"], file, 10);
    if o.timed_out {
        return Some(("HANG", "no answer in 10 s".into()));
    }
    if !matches!(o.code, Some(0 | 1)) {
        return Some(("CRASH", format!("{} {}", o.status(), first_error(&o.err_text()))));
    }
    if !judge {
        return None;
    }
    let mut verdict = t.judge_check(file);
    if o.ok() && verdict.as_ref().is_err_and(|e| e.contains("E0601")) {
        // Only `run` needs a `main`.
        verdict = t.judge_check_as(file, &["--crate-type=lib"]);
    } else if !o.ok() && verdict.is_ok() {
        // rustc skips tests unless asked; Tovi may report errors in them.
        verdict = t.judge_check_as(file, &["--test"]);
    }
    match (o.ok(), verdict) {
        // A rustc that dies or gives up is no judge.
        (true, Err(e)) if e.starts_with("exit 1\n") => Some(("ACCEPTED INVALID", first_error(&e))),
        (false, Ok(())) if !messages(&o).contains("unsupported") => Some(("REFUSED VALID", first_error(&messages(&o)))),
        (true, Ok(())) => {
            // Both accept: the results must agree too, if the program ends.
            let bin = t.fresh("bin");
            let built = t.judge_build(file, &bin);
            let want = t.exec(&mut std::process::Command::new(if built.is_ok() { &bin } else { &t.rustc }), 2);
            let _ = std::fs::remove_file(&bin);
            if built.is_err() || !matches!(want.code, Some(0 | 3..)) {
                return None;
            }
            let got = tovi_run(t, Mode::Run, file);
            differ(&want, &got).filter(|k| *k != Kind::Message).map(|k| ("WRONG RESULT", format!("{k:?}")))
        }
        _ => None,
    }
}

/// Remove pieces while the same thing stays wrong.
fn smaller(text: Vec<u8>, limit: Duration, mut still: impl FnMut(&[u8]) -> bool) -> Vec<u8> {
    let end = Instant::now() + limit;
    let mut parts: Vec<Vec<u8>> = match String::from_utf8(text) {
        Ok(s) => tokens(&s).into_iter().map(String::into_bytes).collect(),
        Err(e) => e.into_bytes().into_iter().map(|b| vec![b]).collect(),
    };
    let mut size = parts.len() / 2;
    while size > 0 {
        let mut i = 0;
        let mut any = false;
        while i < parts.len() {
            if Instant::now() > end {
                return parts.concat();
            }
            let mut q = parts.clone();
            q.drain(i..(i + size).min(q.len()));
            if still(&q.concat()) {
                parts = q;
                any = true;
            } else {
                i += size;
            }
        }
        if !(any && size == 1) {
            size /= 2;
        }
    }
    parts.concat()
}

pub fn main(t: &Tools, o: &Options) -> i32 {
    let mut pool: Vec<String> = table::valid().into_iter().chain(table::invalid()).map(|c| c.text).collect();
    pool.sort();
    type Found = BTreeMap<(&'static str, String), (usize, String)>;
    let found: Mutex<Found> = Mutex::default();
    let done = Mutex::new((0usize, 0usize));
    parallel(o.cases, o.jobs, |i| {
        let seed = case_seed(o.seed, i);
        let mut r = Rng::new(seed);
        let (text, huge) = damaged(&mut r, &pool);
        let judge = o.judge && !huge;
        let bad = wrong(t, &text, judge);
        {
            let mut d = done.lock().unwrap();
            d.0 += 1;
            d.1 += huge as usize;
        }
        let Some((what, sig)) = bad else { return true };
        let path = t.failures.join(format!("garbage_{seed}.tovi"));
        write(&path, &text);
        let first = {
            let mut f = found.lock().unwrap();
            let e = f.entry((what, sig.clone())).or_insert((0, path.display().to_string()));
            e.0 += 1;
            e.0 == 1
        };
        if first && o.shrink_secs > 0 {
            let limit = Duration::from_secs(o.shrink_secs);
            let small = smaller(text, limit, |b| wrong(t, b, judge).is_some_and(|w| w.0 == what && w.1 == sig));
            write(&t.failures.join(format!("garbage_{seed}_small.tovi")), &small);
            let mut f = found.lock().unwrap();
            f.get_mut(&(what, sig)).unwrap().1 = format!("{}\n    {}", t.failures.join(format!("garbage_{seed}_small.tovi")).display(), clip(&format!("{:?}", String::from_utf8_lossy(&small)), 300));
        }
        found.lock().unwrap().values().map(|x| x.0).sum::<usize>() < o.stop_after
    });
    let found = found.into_inner().unwrap();
    let done = done.into_inner().unwrap();
    println!("{} damaged programs checked, {} of them very deep or long (seed {})", done.0, done.1, o.seed);
    println!("PROBLEMS: {}", found.values().map(|x| x.0).sum::<usize>());
    for ((what, sig), (n, path)) in &found {
        println!("  {what} x{n}: {sig}\n    {path}");
    }
    // Refusing a valid program is worth knowing but breaks no promise by itself.
    if found.keys().any(|k| k.0 != "REFUSED VALID") { 1 } else { 0 }
}
