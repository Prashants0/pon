//! Moves, borrows, mutability, initialisation, inference and declarations,
//! against rustc's verdict for every case.
mod common;
use common::*;

/// Declarations that the cases use.
const PRELUDE: &str = include_str!("prelude.txt");

const OWNERS: &str = include_str!("owners_prelude.txt");

const CHOICES: &str = include_str!("choice_prelude.txt");

fn whole(prelude: &str, case: &str) -> String {
    let item = ["fn ", "#[", "struct ", "enum ", "const ", "impl "].iter().any(|w| case.starts_with(w));
    let case = case.replace("\\N", "\n");
    if item { format!("{prelude}{case}\nfn main() {{}}") } else { format!("{prelude}fn t() {{ {case} }}\nfn main() {{}}") }
}

fn ours(src: &str) -> String { match compile(src) { Ok(_) => "ok".into(), Err(d) => d[0].code.into() } }

#[test]
fn numbers_and_structs() { table("borrows", PRELUDE, include_str!("borrows.txt")) }

#[test]
fn texts_and_vectors() { table("owners", OWNERS, include_str!("owners.txt")) }

#[test]
fn kept_references() { table("kept_table", include_str!("kept_prelude.txt"), include_str!("kept.txt")) }

#[test]
fn choices() { table("choices", CHOICES, include_str!("choice_table.txt")) }

/// A table in the format of `verdicts.txt`.
fn table(name: &str, prelude: &str, text: &str) {
    let cases: Vec<(&str, &str)> = text.lines().filter(|l| !l.is_empty() && !l.starts_with("//"))
        .map(|l| l.split_once(" | ").expect(l)).collect();
    let srcs: Vec<String> = cases.iter().map(|c| whole(prelude, c.1)).collect();
    let theirs = if have_rustc() { Some(rustc_rejects(&srcs, &temp_dir(name))) } else { None };
    let mut wrong = 0;
    for (i, (want, case)) in cases.iter().enumerate() {
        let mut got = ours(&srcs[i]);
        let mut why = String::new();
        if let Some(t) = &theirs {
            match &t[i] {
                None if got != "ok" => got = format!("rust {got}"),
                Some(e) => { why = e.clone(); if got == "ok" { got = "WRONG".into() } }
                _ => {}
            }
        }
        if got == *want || theirs.is_none() && got == want.trim_start_matches("rust ") { continue }
        eprintln!("expected {want}, got {got}: {case} // {why}");
        wrong += 1;
    }
    assert_eq!(wrong, 0);
}

/// Every statement, and pair of statements, that these can form.
fn statements() -> Vec<String> {
    // What can be done with a `w: W`, with `n: N2` and an `i: usize` beside it.
    let uses = [
        "eatw(w);", "eatn2(w.a);", "w.a = N2 { x: 7, y: 8 };", "w = W::new();", "w.k;", "w.a.x += 1;", "w.arr[i] = 1;", "w.add(w.k);", "w.inc();", "let _ = w;",
        "let v = w;", "let z = w.b.clone();", "n = w.a;", "mm(&mut w.a.x, &mut w.b.x);", "w == W::new();", "n;", "w.b = n;", "n = N2 { x: 1, y: 1 };", "sl(&w.arr);",
    ];
    let mut out = vec![];
    for a in uses {
        for b in uses {
            out.push(format!("{a} {b}"));
            out.push(format!("if cond() {{ {a} }} {b}"));
            out.push(format!("if cond() {{ {a} }} else {{ {b} }} w.k; n.x;"));
            out.push(format!("while cond() {{ {a} if cond() {{ break; }} {b} }}"));
            out.push(format!("for q in 0..2 {{ if q == 1 {{ {a} continue; }} {b} }} w.a.y;"));
            out.push(format!("loop {{ {a} {b} break; }} w.a.y;"));
            out.push(format!("loop {{ {a} if cond() {{ w = W::new(); n = N2 {{ x: 1, y: 1 }}; continue; }} return; {b} }}"));
        }
    }
    let starts = ["let mut w = W::new(); let mut n = N2 { x: 5, y: 6 };", "let mut w; let mut n: N2;", "let w: W; let n: N2;", "let w = W::new(); let n = N2 { x: 5, y: 6 };"];
    let mut all = vec![];
    for (i, s) in out.iter().enumerate() {
        all.push(format!("let i: usize = 1; {} {s}", starts[0]));
        all.push(format!("let i: usize = 1; {} {s}", starts[1 + i % 3]));
    }
    all
}

/// Two arguments that touch the same places in every way.
fn calls() -> Vec<String> {
    let numbers = [
        "w.k", "w.a.x", "w.inc()", "mi(&mut w.k)", "ri(&w.a.x)", "{ w.k = 2; 3 }", "{ w.a.x += 2; 3 }", "w.arr[1]", "w.arr[i]", "sl(&w.arr)", "slm(&mut w.arr)", "{ let v = w; 1 }",
        "eatw(w)", "eatn2(w.a)", "{ i = 2; 1 }", "w.a.x.clone()", "{ w.arr = [4, 5, 6]; 1 }", "{ w = W::new(); 1 }", "5", "w.arr.len() as i32",
    ];
    let calls = [
        "w.add(#);", "mim(&mut w.k, #);", "mim(&mut w.arr[i], #);", "mim(&mut w.a.x, #);", "i2(w.k, #);", "i2(w.inc(), #);", "slm2(&mut w.arr, # as usize);", "rr(&w.a.x, &#);",
        "rm(&w.a.x, &mut #);", "w.k += #;", "w.arr[i] = #;", "w.arr[# as usize % 3] = w.k;", "w.a.x = # + w.a.x;", "let q = w.k + #;", "let q = w.k == #;", "println!(\"{} {}\", w.k, #);",
        "println!(\"{} {}\", w.a.x, #);", "assert_eq!(w.k, #);", "w.arr == [1, #, 3];", "w = W { k: #, a: w.a, b: w.b, arr: w.arr };", "w.a = N2 { x: #, y: w.a.x };", "let q = [w.k, #, w.a.x];",
        "let q = [[1, 2, 3], w.arr][# as usize % 2][w.k as usize % 3];", "let q = W::new().both2(#);", "w.a = { let t = #; w.b };", "for q in w.arr { #; }", "for q in w.k..# { #; break; }",
    ];
    let through = ["let mut w = W::new(); let mut i: usize = 0;", "fn t(w: &mut W, mut i: usize) {"];
    let mut out = vec![];
    for c in calls {
        for n in numbers {
            let c = c.replace('#', n).replace("W::new().both2(", "id(");
            out.push(format!("{} {c}", through[0]));
            out.push(format!("{} {c} }}", through[1]));
        }
    }
    out
}

/// What can be done with values that own memory, in pairs, in and around loops over them.
fn owners() -> Vec<String> {
    let uses = [
        "eat(s);", "look(&s);", "s = mk();", "s.push_str(&t);", "t = s;", "s += &s.clone();", "v.push(s);", "v.push(t.clone());", "v[0] = s;", "look(&v[i]);", "let _ = v;",
        "let w = v;", "s = v[0].clone();", "v = vec![];", "v[i].push('a');", "eats(x);", "s = x.a;", "x.a = mk();", "x.put(&x.b);", "x.put(&s);", "look(&x.a);", "x.v.push(1);",
        "x = S::new();", "stm(&mut x.b);", "eatv(x.v);", "x == S::new();", "println!(\"{s} {:?}\", v);", "x.add(x.get());", "s = x.eat();", "t = format!(\"{s}{t}\");", "i = v.len();",
    ];
    let start = "let mut i = 0; let mut s = mk(); let mut t = mk(); let mut v = vec![mk()]; let mut x = S::new();";
    let mut out = vec![];
    for (i, a) in uses.iter().enumerate() {
        for (j, b) in uses.iter().enumerate() {
            let c = match (i * 31 + j) % 7 {
                0 => format!("if c() {{ {a} }} {b}"),
                1 => format!("if c() {{ {a} }} else {{ {b} }} look(&s); looks(&x); v.len();"),
                2 => format!("while c() {{ {a} if c() {{ break; }} {b} }}"),
                3 => format!("for y in &v {{ {a} look(y); {b} }}"),
                4 => format!("for y in s.split(' ') {{ {a} }} look(&s); {b}"),
                5 => format!("for y in &mut x.v {{ {a} *y += 1; }} {b}"),
                _ => format!("for y in v {{ {a} if y == t {{ continue; }} }} {b}"),
            };
            out.push(format!("{start} {a} {b}"));
            out.push(format!("{start} {c}"));
        }
    }
    // Two arguments or operands.
    let values = ["s", "&s", "s.clone()", "&mut s", "{ eat(s); 1 }", "{ s = mk(); 1 }", "s.len()", "v[0].len()", "&v[i]", "{ v.push(mk()); 1 }", "&x.a", "x.a", "x.put(\"a\")", "x.get()", "&mut x.v", "x.v[0]", "{ i = 3; 1 }", "t", "&v", "v", "1", "'a'", "&s[1..]", "s.trim()"];
    let calls = ["v.push(#);", "s.push_str(#);", "s = s + #;", "x.put(#);", "x.add(#);", "x.v.insert(#, #);", "two(&mut x.v, #);", "v[#] = #;", "v[i] = #;", "x.a = #;", "x = S { a: #, b: s, v: x.v, n: 1 };",
        "println!(\"{:?} {:?}\", s, #);", "println!(\"{:?} {:?}\", #, s);", "let q = s == #;", "let q = [s, #];", "let q = vec![#, t];", "assert_eq!(v.len(), #);", "t = format!(\"{}{}\", s, #);", "for y in #.iter() { s.len(); }", "let q = v.contains(#);", "x.v.resize(#, 1);"];
    for c in calls { for a in values { out.push(format!("{start} {}", c.replacen('#', a, 1).replace('#', "s"))) } }
    out
}

/// The same with values that are one of several things.
fn choosers() -> Vec<String> {
    let uses = [
        "eato(o);", "o = Some(s(\"b\"));", "o = None;", "let _ = o.take();", "look(o.as_deref().unwrap_or(\"\"));", "if let Some(x) = o { eat(x); }", "if let Some(x) = &o { look(x); }",
        "if let Some(x) = &mut o { x.push('a'); }", "k = o.as_ref();", "look(k.unwrap_or(&t.0));", "k = Some(&t.0);", "k = None;", "eatop(e);", "e = op();", "match e { Op::Name(n) => eat(n), _ => {} }",
        "match &e { Op::Name(n) | Op::Pair(n, _) => k = Some(n), _ => {} }", "match &mut e { Op::Pair(n, i) => { n.push('a'); *i += 1; } _ => {} }", "if let Op::Push(i) = e { j = i; }",
        "if let Op::Move { to, x } = e { eat(to); j = x; }", "match e { Op::Pair(_, i) if i > j => j = i, Op::Pair(ref n, _) => look(n), _ => {} }", "let (a, b) = t;", "let (ref a, _) = t; look(a);", "t.0 = s(\"c\");", "eat(t.0);",
        "t = (s(\"d\"), j);", "let (a, _) = &mut t; a.push('b');", "eato(v.pop().flat());", "eato(v[0].take());", "if let Some(x) = v.get_mut(0) { *x = None; }", "k = v[0].as_ref();", "if let Some(Some(x)) = v.last() { look(x); }",
        "v.push(o.clone());", "v.push(o);", "for x in &v { if let Some(y) = x { look(y); } }", "for x in &mut v { *x = None; }", "for x in v { eato(x); }", "let Some(y) = o else { return }; eat(y);", "let Some(y) = &o else { return }; look(y);",
        "while let Some(x) = v.pop() { eato(x); }", "q.next = o;", "o = q.next;", "eat(q.next.unwrap());", "let P { name, .. } = q; eat(name);", "q.name = s(\"n\");", "looks(&q);", "assert!(o == None);", "j = t.1;", "o.insert(s(\"i\")).push('j');",
    ];
    let start = "let mut o = os(true); let mut e = op(); let mut t = (s(\"a\"), 1); let mut v = vec![os(false)]; let mut q = p(); let mut j = 0; let mut k: Option<&String> = None;";
    let mut out = vec![];
    for (i, a) in uses.iter().enumerate() {
        for (n, b) in uses.iter().enumerate() {
            let c = match (i * 37 + n) % 8 {
                0 => format!("if cond() {{ {a} }} {b}"),
                1 => format!("if cond() {{ {a} }} else {{ {b} }} looks(&q); look(&t.0);"),
                2 => format!("while cond() {{ {a} if cond() {{ break; }} {b} }}"),
                3 => format!("match j {{ 0 => {{ {a} }} 1 if cond() => {{ {b} }} _ => {{}} }} {a}"),
                4 => format!("if let Some(z) = o {{ {a} eat(z); }} {b}"),
                5 => format!("if let Some(z) = &o {{ {a} look(z); }} {b}"),
                6 => format!("match &mut e {{ Op::Name(z) => {{ {a} z.push('z'); }} _ => {{ {b} }} }}"),
                _ => format!("loop {{ {a} {b} if cond() {{ o = None; e = op(); t = (s(\"a\"), 1); v = vec![]; q = p(); k = None; continue; }} return; }}"),
            };
            out.push(format!("{start} {a} {b}"));
            out.push(format!("{start} {c}"));
        }
    }
    out.iter().map(|c| c.replace("v.pop().flat()", "v.pop().unwrap()")).collect()
}

/// Whatever we accept, rustc accepts; and there are few cases that only rustc accepts.
fn compare(name: &str, prelude: &str, cases: Vec<String>, most_refused: usize) {
    if !have_rustc() { return }
    // All of them take rustc a minute; `TOVI_ALL_CASES=1` asks for that.
    let some = if std::env::var("TOVI_ALL_CASES").is_ok() { 1 } else { 5 };
    let cases: Vec<String> = cases.into_iter().step_by(some).collect();
    let srcs: Vec<String> = cases.iter().map(|c| whole(prelude, c)).collect();
    let (mut wrong, mut both, mut neither, mut refused) = (0, 0, 0, 0);
    // A big file takes rustc longer than a few small ones.
    for (part, cases) in srcs.chunks(500).zip(cases.chunks(500)) {
        let theirs = rustc_rejects(part, &temp_dir(name));
        for ((src, case), their) in part.iter().zip(cases).zip(theirs) {
            match (compile(src), their) {
                (Ok(_), None) => both += 1,
                (Err(_), Some(_)) => neither += 1,
                (Ok(_), Some(e)) => { wrong += 1; eprintln!("== accepted, but rustc says {e}\n   {case}") }
                (Err(d), None) => {
                    refused += 1;
                    eprintln!("== only here {:?}: {case}", d[0]);
                }
            }
        }
    }
    eprintln!("{name}: {both} accepted by both, {neither} by neither, {refused} only by rustc, {wrong} only here");
    assert!(both > 40 && neither > 40);
    assert_eq!(wrong, 0);
    assert!(refused <= most_refused);
}

#[test]
fn pairs_of_statements() { compare("statements", PRELUDE, statements(), 0) }

#[test]
fn pairs_of_arguments() { compare("calls", PRELUDE, calls(), 5) }

#[test]
fn pairs_with_owners() { compare("owners_pairs", OWNERS, owners(), 1) }

#[test]
fn pairs_with_choices() { compare("choices_pairs", CHOICES, choosers(), 0) }
