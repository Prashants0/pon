//! Tests whether a number is one of several. TOVI_CASES, TOVI_SEED.
mod common;
use common::{compare, random::Rng, run_ir, run_ssa};
use tovi_ir::*;
use tovi_opt::{Options, Use, optimize_in_program_for, pass};
use tovi_ssa::{Func, Op, interp::mask};
use std::collections::HashMap;

fn front(src: &str) -> Vec<IrFn> {
    let items = tovi_front::scan(src).unwrap_or_else(|d| panic!("{d:?}\n{src}"));
    let mut sigs = tovi_front::Sigs::new();
    for i in &items { let s = sigs.intern(&i.name); sigs.set(s, Some(i.sig.clone())) }
    let mut funcs = items.iter().filter(|i| i.is_fn()).map(|i| match tovi_front::lower_fn(&src[i.start as usize..i.end as usize], i, &sigs) { Ok(l) => l.ir, Err(d) => panic!("{d:?}\n{src}") }).collect();
    tovi_front::complete(&mut funcs, &sigs);
    funcs
}
/// What it becomes on ARM64 and on x86-64, after both gave the right answer for all inputs.
fn best(src: &str, inputs: &[Vec<u64>]) -> [Func; 2] {
    let fns = front(src);
    let o = Options { overflow_checks: false, ..Options::default() };
    for o in [o, Options { passes: u32::MAX & !pass::SOON, ..o }] { compare(&fns, fns[0].sym, inputs, o, 20_000).unwrap_or_else(|e| panic!("{e}\n{src}")); }
    [Platform::LinuxArm64, Platform::LinuxX64].map(|p| {
        let f = optimize_in_program_for(&fns[0], &|s| fns.iter().find(|f| f.sym == s), &|_| Use::default(), o, p).func;
        tovi_ssa::verify::verify(&f).unwrap_or_else(|e| panic!("{e}\n{src}\n{}", tovi_opt::print(&f)));
        let map = HashMap::from([(f.sym, f.clone())]);
        for a in inputs {
            let (want, got) = (run_ir(&fns, fns[0].sym, a, false, 20_000), run_ssa(&map, f.sym, a, 20_000, &HashMap::new()));
            assert_eq!((&want.0, &want.1), (&got.0, &got.1), "{a:?}\n{src}\n{}", tovi_opt::print(&f));
        }
        f
    })
}
fn count(f: &Func, is: impl Fn(&Op) -> bool) -> usize { f.blocks.iter().flat_map(|b| &b.nodes).filter(|v| is(&f.node(**v).op)).count() }
fn tests(f: &Func) -> usize { count(f, |o| matches!(o, Op::Cmp { .. })) }

#[test]
fn fewer_tests() {
    let all: Vec<Vec<u64>> = (0..300).chain([0x7F_FFFF, u32::MAX as u64]).map(|x| vec![x]).collect();
    let of = |ty: &str, test: &str| {
        let inputs: Vec<Vec<u64>> = if ty == "u8" { all[..256].to_vec() } else { all.clone() };
        best(&format!("fn f(x: {ty}) -> bool {{ {test} }}"), &inputs).map(|f| { println!("{}", tovi_opt::print(&f)); tests(&f) })
    };
    // Letters, digits and one more
    assert_eq!(of("u32", "(x >= 97 && x <= 122) || (x >= 65 && x <= 90)"), [1, 1]);
    assert_eq!(of("u32", "(x >= 97) & (x <= 122) | (x >= 65) & (x <= 90) | (x >= 48) & (x <= 57) | (x == 95)"), [3, 3]);
    assert_eq!(of("u8", "(x == 97) | (x == 65)"), [2, 1]);
    assert_eq!(of("u8", "(x != 97) & (x != 65)"), [2, 1]);
    assert_eq!(of("i32", "(x == 3) | (x == 4) | (x == 5)"), [1, 1]);
    assert_eq!(of("i32", "(x == 3) | (x == 9)"), [2, 2]);
    // On ARM64 the difference of two bytes takes one instruction more.
    assert_eq!(of("u8", "(x >= 97) & (x <= 122)"), [2, 1]);
    assert_eq!(of("u8", "(x >= 97) & (x <= 122) | (x >= 65) & (x <= 90)"), [1, 1]);
    // Of both signs
    assert_eq!(of("i32", "(x >= 0) & (x < 8)"), [1, 1]);
    assert_eq!(of("i32", "(x < -3) | (x >= 8)"), [2, 1]);
    assert_eq!(of("i32", "x >= 0 && x < 8"), [1, 1]);
    // Up to an end of the numbers with a sign: one comparison, without a difference
    for (test, op, c) in [("(x == 0) | (x < 1)", CmpOp::Lt, 1), ("(x != 0) & (x >= 1)", CmpOp::Ge, 1), ("(x == 5) | (x >= 6)", CmpOp::Ge, 5), ("(x == -2) | (x < -2)", CmpOp::Lt, -1i32 as u32 as u64), ("(x == 0) | (x > 0)", CmpOp::Ge, 0), ("(x == -1) | (x < -1)", CmpOp::Lt, 0)] {
        for f in best(&format!("fn f(x: i32) -> bool {{ {test} }}"), &all) {
            assert!(tests(&f) == 1 && count(&f, |o| matches!(o, Op::Bin { .. })) == 0, "{test}\n{}", tovi_opt::print(&f));
            assert!(count(&f, |o| matches!(o, Op::Cmp { op: o, b, .. } if *o == op && f.node(*b).op == Op::Const(c))) == 1, "{test}\n{}", tovi_opt::print(&f));
        }
    }
    // Many of them look into a word where that is worth it.
    assert_eq!(of("u8", "(x == 33) | (x == 38) | (x == 40) | (x == 47) | (x == 61)"), [5, 2]);
    assert_eq!(of("u8", "(x != 33) & (x != 38) & (x != 40) & (x != 47) & (x != 61)"), [5, 2]);
    // Too far apart
    assert_eq!(of("u8", "(x == 1) | (x == 38) | (x == 40) | (x == 47) | (x == 161)"), [5, 5]);
}

/// What is added to one of two loads does not stand between them.
#[test]
fn two_loads_stay_together() {
    let f = &front("struct P { a: u64, b: u64 }\nfn f(p: &P) -> u64 { let a = p.a; let b = p.b; (a + 16) + b * 24 }")[0];
    for p in [Platform::LinuxArm64, Platform::LinuxX64] {
        let f = optimize_in_program_for(f, &|_| None, &|_| Use::default(), Options { overflow_checks: false, ..Options::default() }, p).func;
        let together = f.blocks.iter().any(|b| b.nodes.windows(2).any(|w| w.iter().all(|&v| matches!(f.node(v).op, Op::Load { .. }))));
        assert!(together, "{}", tovi_opt::print(&f));
    }
}

/// Several numbers at once. ARM64 does as well with one test for each.
#[test]
fn one_test_for_all() {
    let small: Vec<u64> = vec![0, 1, 2, 7, 8, 9, 127, 128, 200, 255];
    let inputs: Vec<Vec<u64>> = small.iter().flat_map(|&x| small.iter().map(move |&y| vec![x, y])).collect();
    let of = |ty: &str, test: &str| best(&format!("fn f(x: {ty}, y: {ty}) -> bool {{ {test} }}"), &inputs).map(|f| { println!("{}", tovi_opt::print(&f)); tests(&f) });
    assert_eq!(of("i8", "(x >= 0) & (x < 8) & (y >= 0) & (y < 8)"), [2, 1]);
    assert_eq!(of("i8", "x < 0 || x >= 8 || y < 0 || y >= 8"), [2, 1]);
    assert_eq!(of("u8", "(x == 7) & (y == 0)"), [2, 1]);
    assert_eq!(of("u8", "(x != 7) | (y != 0)"), [2, 1]);
    assert_eq!(of("u8", "(x == 7) | (y == 0)"), [2, 2]);
    assert_eq!(of("u8", "(x == 7) & (y == 9)"), [2, 2]);
    assert_eq!(of("u8", "(x < 8) & (y < 9)"), [2, 2]);
}

const TYPES: [(&str, Ty); 8] = [("u8", Ty::U8), ("i8", Ty::I8), ("u16", Ty::U16), ("i32", Ty::I32), ("u32", Ty::U32), ("i64", Ty::I64), ("u64", Ty::U64), ("usize", Ty::Usize)];

/// `||` or `&&` of tests of two numbers, sometimes after a conversion.
fn chain(r: &mut Rng, signed: bool, marks: &mut Vec<u64>) -> String {
    let (all, short) = (r.one_in(2), r.one_in(2));
    let near = [0, 30, 60, 90, 190][r.below(5)];
    let parts: Vec<String> = (0..2 + r.below(7)).map(|_| {
        let x = if r.one_in(4) { "y" } else { "x" };
        // The other one of a pair that differs in one bit, or a new one
        let lo = match marks.last() { Some(m) if r.one_in(3) => m ^ 1 << r.below(7), Some(m) if r.one_in(4) => m + 1, _ => near + r.below(40) as u64 } & 127;
        let hi = lo + if r.one_in(2) { 0 } else { r.below(12) as u64 };
        marks.extend([lo, hi]);
        let to = r.below(TYPES.len());
        let (x, signed) = if r.one_in(4) { (format!("({x} as {})", TYPES[to].0), TYPES[to].0.starts_with('i')) } else { (x.to_string(), signed) };
        let t = if signed && r.one_in(4) { format!("{x} >= {}{lo} && {x} < {}", if r.one_in(2) { "-" } else { "" }, hi.min(127)) } else if r.one_in(8) { format!("{x} < {}", 1 << r.below(7)) } else if hi == lo { format!("{x} == {lo}") } else if hi > 127 { format!("{x} >= {lo}") } else { format!("{x} >= {lo} && {x} <= {hi}") };
        if all { format!("!({t})") } else { format!("({t})") }
    }).collect();
    parts.join(match (all, short) { (true, true) => " && ", (true, false) => " & ", (false, true) => " || ", _ => " | " })
}

#[test]
fn random() {
    let set = |n: &str, usual: u64| std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(usual);
    let (cases, seed) = (set("TOVI_CASES", 1500), set("TOVI_SEED", 1));
    let (mut looked, mut lost) = (0, 0);
    for case in 0..cases {
        let mut r = Rng(seed << 32 | case);
        let ty = r.below(TYPES.len());
        let mut marks = vec![];
        let test = chain(&mut r, TYPES[ty].0.starts_with('i'), &mut marks);
        let src = format!("fn f(x: {t}, y: {t}) -> u32 {{ if {test} {{ 7 }} else {{ 3 }} }}", t = TYPES[ty].0);
        let of = |m: u64| mask(TYPES[ty].1, m);
        let mut inputs: Vec<Vec<u64>> = vec![];
        for &m in marks.iter().chain(&[0, 63, 64, 127, 128, 255, 256, 1 << 31, 1 << 32, 1 << 63, u64::MAX]) {
            for x in [m, m.wrapping_add(1), m.wrapping_sub(1), m ^ 32, m + 256 * (m < 1 << 32) as u64] { inputs.push(vec![of(x), of(r.pick(&marks))]); inputs.push(vec![of(r.pick(&marks)), of(x.wrapping_neg())]); }
        }
        let [arm, x64] = best(&src, &inputs);
        looked += (count(&x64, |o| matches!(o, Op::Bin { op: BinOp::Shr, .. })) > 0) as u32;
        lost += (count(&arm, |o| matches!(o, Op::Bin { op: BinOp::And, .. })) > 0) as u32;
    }
    println!("{cases} cases, {looked} looks into a word, {lost} with an `&`");
    assert!(cases < 1000 || looked > 20 && lost > 100, "{looked} {lost}");
}
