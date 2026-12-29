//! Right programs with one small change: a bound, a kind of closure, a type in a signature, a `move`,
//! a `mut`, a `&` or a lifetime is another one, or a statement stands twice or elsewhere. Most are wrong
//! then, and rustc must say of each what we do; where both accept, they must do the same.
//!
//! The right programs are those of `features/*.txt`. PON_FUZZ_SEED and PON_FUZZ_ROUNDS (of 600 programs)
//! look at others, and PON_FUZZ_WHY shows what only we refuse.
#[path = "common/kept.rs"]
#[allow(dead_code)]
mod kept;
#[path = "common/mixed.rs"]
#[allow(dead_code)]
mod mixed;
mod common;
use common::*;
use kept::Rng;

const TRAITS: [&str; 16] = ["Copy", "Clone", "Debug", "Display", "PartialEq", "Eq", "PartialOrd", "Ord", "Hash", "Default", "Iterator", "Fn", "FnMut", "FnOnce", "Sized", "ToString"];
const PRIMS: [&str; 8] = ["i32", "u8", "i64", "usize", "f64", "bool", "char", "String"];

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

/// Where dereference, unsizing and reborrowing meet. Each operator is
/// independently optional, so the last step is not always a legal coercion.
fn references(r: &mut Rng) -> String {
    let mut value = r.pick(&["[2, 4]", "vec![2, 4]", "Box::new([2, 4])", "Box::new(vec![2, 4])",
        "std::rc::Rc::new([2, 4])", "std::rc::Rc::new(vec![2, 4])"]).to_string();
    for _ in 0..r.below(3) { value = format!("{}{value}", r.pick(&["&", "&mut "])) }
    let arg = format!("{}{}a", r.pick(&["", "&", "&mut "]), r.pick(&["", "", "*", "**"]));
    let by = r.pick(&["&", "&mut "]);
    let ty = r.pick(&["[i32]", "[i32; 2]", "Vec<i32>"]);
    let (head, test) = match r.below(5) {
        0 => (format!("fn size<T>(a: {by}[T]) -> usize {{ a.len() }}"), format!("size({arg})")),
        1 => (format!("fn size(a: {by}{ty}) -> usize {{ a.len() }}"), format!("size({arg})")),
        2 => (String::new(), format!("{{ let b: {by}{ty} = {arg}; b.len() }}")),
        3 => ("struct S<'a> { v: &'a [i32] }".into(), format!("S {{ v: {arg} }}.v.len()")),
        _ => (String::new(), format!("({arg}).iter().count()")),
    };
    format!(r#"{head} fn main() {{ let mut a = {value}; let n = {test}; println!("{{n}}"); }}"#)
}

#[test]
fn changed_programs_agree_with_rustc() {
    if !have_rustc() { return }
    let mut hunt = Hunt::default();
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
        // Keep the feature-table seed stream stable when adding families.
        if std::env::var_os("PON_FUZZ_SEED").is_some() {
            srcs.extend((0..100).map(|_| references(&mut r)));
            while srcs.len() < 750 {
                let src = format!("{}fn main() {{ {} }}", mixed::ITEMS, mixed::body(&mut r));
                srcs.extend(change(&mut r, &src).filter(|s| *s != src));
            }
        }
        let mut runs = vec![];
        for (src, theirs) in srcs.iter().zip(hunt_errors(&srcs, &dir)) {
            // An error can be given at a wrong place, in the file of another program.
            let Some(ours) = hunt.check(src, None) else {
                if let Some(e) = theirs { hunt.record(&e, "crash") }
                continue
            };
            let theirs = if ours.is_ok() && theirs.is_some() { hunt_accepts(src, &dir, 0).err() } else { theirs };
            // A trait that is only for tests gives a method a second meaning in all code, for `rustc --test`. Pon says so where
            // a test calls it; without any test, it goes by the ordinary program.
            let theirs = theirs.filter(|e| !(ours.is_ok() && e.contains("multiple applicable items") && !src.contains("#[test]") && rustc_accepts(src, &dir, 0).is_ok()));
            match (ours, theirs) {
                (Ok(p), None) => {
                    counts[0] += 1;
                    let Some(end) = hunt.interpret(&p, 2_000_000) else { wrong += 1; continue };
                    if end.1 != End::GaveUp { runs.push((src.clone(), end)) }
                }
                (Err(d), Some(e)) => { counts[1] += 1; hunt.record(&e, d[0].code) }
                (Ok(_), Some(e)) => { wrong += 1; hunt.record(&e, "accepted"); hunt.accepted(&e, src) }
                (Err(d), None) => {
                    counts[2] += 1;
                    if why { eprintln!("-- only here {}: {}\n{src}", d[0].code, d[0].message) }
                    *refused.entry(d[0].code.to_string()).or_default() += 1;
                }
            }
        }
        let theirs = hunt.runs(&runs.iter().map(|r| r.0.clone()).collect::<Vec<_>>(), &dir);
        for ((src, ours), theirs) in runs.iter().zip(&theirs) {
            if theirs.1 == End::GaveUp { continue }
            // What fails in an `index` of a program itself, rustc reports where that is called.
            if let (true, (a, End::Panic(.., m)), (b, End::Panic(.., n))) = (src.contains("Index<"), ours, theirs) && a == b && m == n { continue }
            // A panic runs no `drop` here, see the guide; in Rust, what that prints comes after the message.
            if let (true, (a, End::Panic(.., m)), (b, End::Panic(.., n))) = (src.contains("Drop for"), ours, theirs) && a == b && n.starts_with(&**m) { continue }
            // The order of a `HashMap` is another one each time.
            let shown = |s: &str| { let mut s: Vec<char> = s.chars().collect(); if src.contains("Hash") { s.sort() } s };
            if shown(&ours.0) != shown(&theirs.0) || !same_end(&ours.1, &theirs.1) { wrong += 1; hunt.note("differs", src) }
        }
    }
    eprintln!("both accept {}, both refuse {}, only we refuse {}: {refused:?}", counts[0], counts[1], counts[2]);
    hunt.finish(&temp_dir("reduce_changed"));
    assert_eq!(wrong, 0);
    assert!(counts[0] > 100 && counts[1] > 100, "the changes say too little");
}

#[test]
fn reducer_keeps_the_same_error() {
    let src = "fn unused() {} fn main() { let a = 1; let mut x = true; }";
    let reduced = reduce(src, |s| s.contains("fn main") && s.contains("x = true") && compile(s).is_ok());
    assert!(reduced.contains("x = true") && !reduced.contains("unused") && !reduced.contains("mut") && !reduced.contains("a = 1"), "{reduced}");
}

#[test]
fn syntax_errors_do_not_hide_later_programs() {
    if !have_rustc() { return }
    let srcs = ["fn main() {", "fn main() {}", "fn main() { let x: i32 = false; }"].repeat(6).into_iter().map(String::from).collect::<Vec<_>>();
    for (i, e) in rustc_rejects(&srcs, &temp_dir("syntax_batches")).iter().enumerate() {
        assert_eq!(e.is_none(), i % 3 == 1);
        if i % 3 == 2 { assert!(e.as_deref().unwrap().contains("E0308")) }
    }
}

// Most pairs are deliberately unrelated. Only ask rustc about the ones
// Pon accepts. Even while diagnosing a mismatch it must never project a
// pattern field from the wrong kind of type.
#[test]
fn pattern_shapes() {
    if !have_rustc() { return }
    let dir = temp_dir("patterns");
    let mut hunt = Hunt::default();
    let mut accepted = vec![];
    let items = "struct P { n: i32 } struct Q(i32); enum E { A, B(i32), C { n: i32 } }";
    for ty in ["()", "bool", "i32", "char", "f64", "&str", "String", "P", "Q", "E", "(i32,)", "(i32, i32)", "Option<i32>",
               "Result<i32, bool>", "[i32; 1]", "Vec<i32>", "&[i32]", "Box<i32>", "&dyn std::fmt::Debug"] {
        for by in ["", "&", "&mut ", "&&", "&mut &"] {
            for pat in ["_", "v", "ref v", "v @ 1", "&v", "&mut v", "()", "true", "0", "'a'", "\"x\"", "0..=2", "1 | 2",
                        "P { n: v }", "Q(v)", "E::A", "E::B(v)", "E::C { n: v }", "(v,)", "(v, _)", "Some(v)", "None",
                        "Ok(v)", "Err(v)", "[v, ..]", "[.., v]", "[v, _]", "v @ [..]", "Some(Ok(v))", "Some(Err(v))"] {
                let src = format!("{items} fn f(x: {by}{ty}) {{ if let {pat} = x {{ }} }} fn main() {{}}");
                if let Some(Ok(_)) = hunt.check(&src, None) { accepted.push(src) }
            }
        }
    }
    for (src, e) in accepted.iter().zip(rustc_rejects(&accepted, &dir)) {
        if let Some(e) = e { hunt.record(&e, "accepted"); hunt.accepted(&e, src) }
    }
    hunt.finish(&dir);
}

#[test]
fn crate_paths_in_batches() {
    if !have_rustc() { return }
    let dir = temp_dir("crate_paths");
    let srcs = [r#"const N: i32 = 3; fn main() { println!("crate::N {}", crate  ::N); }"#.to_owned()];
    assert_eq!(hunt_errors(&srcs, &dir), [None]);
    assert_eq!(rustc_run_all(&srcs, &dir), [("crate::N 3\n".into(), End::Done)]);
}

#[test]
fn control_characters_in_batches() {
    if !have_rustc() { return }
    let srcs = [r#"fn main() { for n in 1u8..=4 { print!("{}", n as char); } }"#.to_owned(), "fn main() { panic!() }".to_owned()];
    let runs = rustc_run_all(&srcs, &temp_dir("control_chars"));
    assert_eq!(runs[0], ("\x01\x02\x03\x04".into(), End::Done));
    assert!(matches!(runs[1].1, End::Panic(..)));
}

#[test]
fn errors_in_test_items() {
    if !have_rustc() { return }
    let dir = temp_dir("test_items");
    let srcs = [
        "fn main() {}".to_owned(),
        "#[cfg(test)] mod tests { #[test] fn t() { missing(); } } fn main() {}".to_owned(),
        "#[test] fn t() { assert_eq!(1, 1); } fn main() {}".to_owned(),
    ];
    let errors = hunt_errors(&srcs, &dir);
    assert!(errors[0].is_none() && errors[2].is_none());
    assert!(errors[1].as_deref().unwrap().contains("E0425"));
    assert!(hunt_accepts(&srcs[1], &dir, 0).is_err());
}
