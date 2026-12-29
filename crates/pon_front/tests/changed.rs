//! Right programs with one small change: a bound, a kind of closure, a type in a signature, a `move`,
//! a `mut`, a `&` or a lifetime is another one, or a statement stands twice or elsewhere. Most are wrong
//! then, and rustc must say of each what we do; where both accept, they must do the same.
//!
//! The right programs are those of `features/*.txt`. PON_FUZZ_SEED and PON_FUZZ_ROUNDS (of 600 programs)
//! look at others, and PON_FUZZ_WHY shows what only we refuse.
#[path = "common/kept.rs"]
#[allow(dead_code)]
mod kept;
mod common;
use common::*;
use kept::Rng;

const TRAITS: [&str; 16] = ["Copy", "Clone", "Debug", "Display", "PartialEq", "Eq", "PartialOrd", "Ord", "Hash", "Default", "Iterator", "Fn", "FnMut", "FnOnce", "Sized", "ToString"];
const PRIMS: [&str; 8] = ["i32", "u8", "i64", "usize", "f64", "bool", "char", "String"];

/// The tokens of a program: words with their `'` or `!`, literals, and single signs. Without what is between them.
fn tokens(src: &str) -> Vec<(usize, usize)> {
    let (s, mut at, mut out) = (src.as_bytes(), 0, vec![]);
    let word = |c: u8| c == b'_' || c.is_ascii_alphanumeric();
    while at < s.len() {
        let from = at;
        at += 1;
        match s[from] {
            c if c.is_ascii_whitespace() => continue,
            b'/' if s.get(at) == Some(&b'/') => { while at < s.len() && s[at] != b'\n' { at += 1 } continue }
            b'"' => { while at < s.len() && s[at] != b'"' { at += 1 + (s[at] == b'\\') as usize } at += 1 }
            b'\'' if s.get(at) == Some(&b'\\') || s.get(at + 1) == Some(&b'\'') => { at += 1; while at < s.len() && s[at] != b'\'' { at += 1 } at += 1 }
            c if word(c) || c == b'\'' => while at < s.len() && word(s[at]) { at += 1 },
            _ => while !src.is_char_boundary(at) { at += 1 },
        }
        out.push((from, at.min(s.len())));
    }
    out
}

/// The program with one change, if that finds a place.
fn change(r: &mut Rng, src: &str) -> Option<String> {
    let t = tokens(src);
    let text = |i: usize| t.get(i).map_or("", |t| &src[t.0..t.1]);
    let put = |from: usize, to: usize, new: &str| Some(format!("{}{new}{}", &src[..t[from].0], &src[t[to].1..]));
    let places = |is: &dyn Fn(usize) -> bool| (0..t.len()).filter(|&i| is(i)).collect::<Vec<_>>();
    let some = |r: &mut Rng, l: Vec<usize>| if l.is_empty() { None } else { Some(l[r.below(l.len())]) };
    let bound = |i: usize| i > 0 && (TRAITS.contains(&text(i)) || text(i).starts_with(|c: char| c.is_ascii_uppercase())) && (text(i - 1) == "+" || text(i - 1) == ":" && text(i.wrapping_sub(3)) != ":" && text(i.wrapping_sub(2)) != ":" && text(i + 1) != ":");
    // The statements: from after a `;`, `{` or `}` to a `;`, with no bracket that is only opened or closed.
    let statement = |i: usize| {
        if !matches!(text(i.wrapping_sub(1)), ";" | "{" | "}") { return None }
        let mut depth = 0i32;
        for j in i..t.len() {
            match text(j) { "(" | "[" | "{" => depth += 1, ")" | "]" | "}" => depth -= 1, ";" if depth == 0 => return Some(j), _ => {} }
            if depth < 0 { return None }
        }
        None
    };
    match r.below(16) {
        // Without a bound, or with another one.
        0 | 1 => {
            let i = some(r, places(&bound))?;
            let simple = matches!(text(i + 1), "+" | ">" | "," | "{" | ")" | ";");
            if !simple || r.chance(40) { return put(i, i, r.pick(&TRAITS[..11])) }
            if text(i + 1) == "+" { put(i, i + 1, "") } else { put(i - 1, i, "") }
        }
        2 => { let i = some(r, places(&|i| matches!(text(i), "Fn" | "FnMut" | "FnOnce")))?; put(i, i, r.pick(&["Fn", "FnMut", "FnOnce"])) }
        // One less in `#[derive(..)]`.
        3 => {
            let i = some(r, places(&|i| TRAITS.contains(&text(i)) && matches!(text(i - 1), "(" | ",") && matches!(text(i + 1), ")" | ",")))?;
            if text(i + 1) == "," { put(i, i + 1, "") } else if text(i - 1) == "," { put(i - 1, i, "") } else { put(i, i, "") }
        }
        4 | 5 => { let i = some(r, places(&|i| PRIMS.contains(&text(i))))?; put(i, i, r.pick(&PRIMS)) }
        // A type parameter instead of another type, and the other way round.
        6 => { let i = some(r, places(&|i| text(i).len() == 1 && text(i).starts_with(|c: char| c.is_ascii_uppercase())))?; put(i, i, r.pick(&["i32", "String", "T", "U", "&T"])) }
        7 => { let i = some(r, places(&|i| text(i) == "move"))?; put(i, i, "") }
        8 => { let i = some(r, places(&|i| text(i) == "|" && matches!(text(i - 1), "(" | "=" | "," | "{")))?; put(i, i, "move |") }
        9 => { let i = some(r, places(&|i| text(i) == "mut"))?; put(i, i, "") }
        10 => { let i = some(r, places(&|i| text(i) == "&" && text(i + 1) != "&"))?; if r.chance(50) { put(i, i, "") } else if text(i + 1) == "mut" { put(i, i + 1, "&") } else { put(i, i, "&mut ") } }
        11 => {
            let i = some(r, places(&|i| text(i).len() > 1 && text(i).starts_with('\'') && !text(i).ends_with('\'')))?;
            put(i, i, r.pick(&["'a", "'b", "'static", "'_"]))
        }
        // An argument that is moved, borrowed or copied instead.
        12 | 13 => {
            let i = some(r, places(&|i| matches!(text(i - (i > 0) as usize), "(" | "," | "=" | "+") && matches!(text(i + 1), ")" | "," | ";") && text(i).starts_with(|c: char| c.is_ascii_lowercase())))?;
            let new = match r.below(5) { 0 => format!("&{}", text(i)), 1 => format!("&mut {}", text(i)), 2 => format!("{{ drop({0}); {0} }}", text(i)), 3 => format!("{}.clone()", text(i)), _ => format!("*{}", text(i)) };
            put(i, i, &new)
        }
        // A statement twice, or after the next one.
        k => {
            let i = some(r, places(&|i| statement(i).is_some()))?;
            let j = statement(i)?;
            let one = &src[t[i].0..t[j].1];
            if k == 14 { return put(i, j, &format!("{one} {one}")) }
            let m = statement(j + 1)?;
            put(i, m, &format!("{} {one}", &src[t[j + 1].0..t[m].1]))
        }
    }
}

#[test]
fn changed_programs_agree_with_rustc() {
    if !have_rustc() { return }
    let var = |n: &str| std::env::var(n).ok().and_then(|s| s.parse().ok());
    let (seed, rounds, why) = (var("PON_FUZZ_SEED").unwrap_or(1), var("PON_FUZZ_ROUNDS").unwrap_or(2), std::env::var("PON_FUZZ_WHY").is_ok());
    let mut all = vec![];
    for f in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/features")).unwrap() {
        let text = std::fs::read_to_string(f.unwrap().path()).unwrap();
        // With a `main` of their own, and not many lines that could stand twice for a long time.
        all.extend(text.lines().filter_map(|l| l.strip_prefix("ok | ")).filter(|s| s.contains("fn main") && s.len() < 1500).map(|s| s.replace("\\N", "\n")));
    }
    all.sort();
    let (mut wrong, mut counts) = (0, [0; 3]);
    let mut refused = std::collections::BTreeMap::<String, usize>::new();
    for round in 0..rounds {
        let (mut r, dir) = (Rng((seed + round) << 20), temp_dir(&format!("changed{seed}")));
        let mut srcs = vec![];
        while srcs.len() < 600 { let n = r.below(all.len()); srcs.extend(change(&mut r, &all[n]).filter(|s| *s != all[n])) }
        let mut runs = vec![];
        for (src, theirs) in srcs.iter().zip(rustc_rejects(&srcs, &dir)) {
            // An error can be given at a wrong place, in the file of another program.
            let Ok(ours) = std::panic::catch_unwind(|| compile(src)) else { wrong += 1; eprintln!("== CRASH, rustc: {theirs:?}\n{src}"); continue };
            match (ours, theirs) {
                (Ok(p), None) => {
                    counts[0] += 1;
                    let Ok(end) = std::panic::catch_unwind(|| run(&p, "main", 2_000_000)) else { wrong += 1; eprintln!("== BROKEN\n{src}"); continue };
                    if end.1 != End::GaveUp { runs.push((src.clone(), end)) }
                }
                (Err(_), Some(_)) => counts[1] += 1,
                (Ok(_), Some(_)) if rustc_accepts(src, &dir, 0).is_ok() => counts[0] += 1,
                (Ok(_), Some(e)) => { wrong += 1; eprintln!("== accepted, but rustc says {e}\n{src}") }
                (Err(d), None) => {
                    counts[2] += 1;
                    if why { eprintln!("-- only here {}: {}\n{src}", d[0].code, d[0].message) }
                    *refused.entry(d[0].code.to_string()).or_default() += 1;
                }
            }
        }
        let theirs = rustc_run_all(&runs.iter().map(|r| r.0.clone()).collect::<Vec<_>>(), &dir);
        for ((src, ours), theirs) in runs.iter().zip(&theirs) {
            // What fails in an `index` of a program itself, rustc reports where that is called.
            if let (true, (a, End::Panic(.., m)), (b, End::Panic(.., n))) = (src.contains("Index<"), ours, theirs) && a == b && m == n { continue }
            // A panic runs no `drop` here, see the guide; in Rust, what that prints comes after the message.
            if let (true, (a, End::Panic(.., m)), (b, End::Panic(.., n))) = (src.contains("Drop for"), ours, theirs) && a == b && n.starts_with(&**m) { continue }
            // The order of a `HashMap` is another one each time.
            let shown = |s: &str| { let mut s: Vec<char> = s.chars().collect(); if src.contains("Hash") { s.sort() } s };
            if shown(&ours.0) != shown(&theirs.0) || !same_end(&ours.1, &theirs.1) { wrong += 1; eprintln!("== differs: {ours:?}\n   rustc: {theirs:?}\n{src}") }
        }
    }
    eprintln!("both accept {}, both refuse {}, only we refuse {}: {refused:?}", counts[0], counts[1], counts[2]);
    assert_eq!(wrong, 0);
    assert!(counts[0] > 100 && counts[1] > 100, "the changes say too little");
}
