//! Chosen cases: known traps for optimizers, and simplifications that must happen.
mod common;
use common::{build, compare, random::{INTS, Rng, value}, stages};
use pon_ir::*;
use pon_opt::{Options, optimize, pass};
use pon_ssa::{Func, Op, Term as T};

fn front(src: &str) -> Vec<IrFn> {
    let items = pon_front::scan(src).unwrap_or_else(|d| panic!("{d:?}"));
    let mut sigs = pon_front::Sigs::new();
    for i in &items { let s = sigs.intern(&i.name); sigs.set(s, Some(i.sig.clone())); sigs.set_marks(s, i) }
    let mut funcs = items.iter().map(|i| match pon_front::lower_fn(&src[i.start as usize..i.end as usize], i, &sigs) { Ok(l) => l.ir, Err(d) => panic!("{d:?}\n{src}") }).collect();
    pon_front::complete(&mut funcs, &sigs);
    funcs
}
fn release() -> Options { Options { overflow_checks: false, ..Options::default() } }

/// Run function `at` of `src` on many inputs, with every pass alone and all together.
fn check_fn(fns: &[IrFn], at: usize) {
    let f = &fns[at];
    let mut r = Rng(1);
    let mut args: Vec<Vec<u64>> = (0..60).map(|_| f.locals[..f.param_count as usize].iter().map(|&t| value(&mut r, t)).collect()).collect();
    args.extend((0..8u64).flat_map(|a| (0..8u64).map(move |b| (a, b))).map(|(a, b)| (0..f.param_count as u64).map(|i| [a, b, a + b][i as usize % 3]).map(|v| v & 1 | v).collect::<Vec<_>>())
        .filter(|_| f.locals[..f.param_count as usize].iter().all(|t| t.is_int())));
    if f.param_count == 0 { args.truncate(1) }
    for passes in pass::ALL.iter().map(|p| p.0).chain([0, u32::MAX, u32::MAX & !pass::CLEAN, u32::MAX & !pass::RANGES]) {
        for overflow_checks in [true, false] {
            if let Err(e) = compare(fns, f.sym, &args, Options { overflow_checks, passes }, 20_000) { panic!("passes {passes:#x} checks {overflow_checks}: {e}") }
        }
    }
}
fn check(src: &str) { check_fn(&front(src), 0) }

fn best(src: &str, o: Options) -> Func {
    let fns = front(src);
    optimize(&fns[0], &|s| fns.iter().find(|f| f.sym == s), o).func
}
fn count(f: &Func, p: impl Fn(&Op) -> bool) -> usize { f.blocks.iter().flat_map(|b| &b.nodes).filter(|&&v| p(&f.node(v).op)).count() }
fn checks(f: &Func) -> usize { count(f, |o| !matches!(o, Op::Call { .. } | Op::PrintStr(_) | Op::PrintVal(_)) && o.has_effect(Ty::I32)) }
fn no_checks(src: &str) {
    check(src);
    let f = best(src, Options::default());
    assert_eq!(checks(&f), 0, "checks left in\n{src}\n{}", pon_opt::print(&f));
}

#[test]
fn functions_without_values() {
    check("fn f() -> u32 { if true { panic!(\"a\"); } 5 }");
    check("fn f() { if true { panic!(\"a\"); } }");
    check("fn f() { loop { if true { break; } } }");
    check("fn f() { if false { panic!(\"a\"); } }");
}

/// A choice of two indexes is in range only if both are.
#[test]
fn bounds_of_a_choice() {
    for (x, y) in [("i", "k"), ("k", "i"), ("i", "n"), ("i", "i / 2"), ("n - 1", "k")] {
        check(&format!("fn f(i: usize, k: usize, n: usize, c: bool) -> u32 {{ if i < n {{ let j = if c {{ {x} }} else {{ {y} }}; if j < n {{ 1 }} else {{ 2 }} }} else {{ 3 }} }}"));
        check(&format!("fn f(i: usize, k: usize, c: bool) -> i32 {{ let a = [i as i32, 5, 7]; let n = a.len(); if i < n {{ let j = if c {{ {x} }} else {{ {y} }}; a[j] }} else {{ 3 }} }}"));
    }
}

#[test]
fn copies_around_loops() {
    // Exchanges, where each new value needs the old one of the other.
    check("fn f(n: u32) -> u64 { let mut a = 1u64; let mut b = 2u64; let mut i = 0; while i < n % 50 { let t = a; a = b; b = t; i += 1; } a * 10 + b }");
    check("fn f(n: u32) -> u64 { let mut a = 1u64; let mut b = 2u64; let mut c = 3u64; let mut i = 0; while i < n % 50 { let t = a; a = b; b = c; c = t; i += 1; } a * 100 + b * 10 + c }");
    check("fn f(n: u32) -> u64 { let mut a = 0u64; let mut b = 1u64; let mut i = 0; while i < n % 90 { let t = a + b; a = b; b = t; i += 1; } a }");
    // The value from the turn before the last is used after the loop.
    check("fn f(n: u32) -> u32 { let mut x = 1u32; let mut y; let mut i = 0; loop { y = x; x += 1; i += 1; if i > n % 20 { break; } } y * 100 + x }");
    check("fn f(n: u32) -> u32 { let mut x = 1u32; let mut last = 0; while x < n % 1000 { last = x; x = x * 2 + 1; } last }");
    // The same variable enters a loop twice, or not changed at all.
    check("fn f(n: u64, k: u64) -> u64 { let mut a = k; let mut b = k; let mut i = 0u64; while i < n % 9 { a = a.wrapping_add(b); if a % 3 == 0 { b = a; } i += 1; } a ^ b }");
    check("fn f(n: i32) -> i32 { let k = 7; let mut s = 0; let mut i = 0; while i < n % 9 { let mut j = 0; while j < i { s += k; j += 1; } i += 1; } s + k }");
    // An inner loop that runs zero times.
    check("fn f(n: i32) -> i32 { let mut s = 5; let mut i = 0; while i < 4 { let mut j = n; while j < 3 { if j == s { j += 2; continue; } s = j; j += 1; } i += 1; } s }");
}

#[test]
fn facts_do_not_leak_around_loops() {
    // x is 0 at first only; a fold through the loop parameter would keep it.
    check("fn f(n: u32) -> u32 { let mut x = 0; let mut i = 0; while i < n % 9 { if x == 0 { x = 5; } else { x -= 1; } i += 1; } x }");
    check("fn f(n: i32) -> i32 { let mut x = 10; loop { if x < n { return x; } x -= 3; if x < -100 { break; } } x }");
    check("fn f(a: i32, b: i32) -> i32 { let mut s = 0; let mut i = a; while i < b { s += b - i; i += 1000000000; } s }");
    // The counter jumps over the end of the type.
    check("fn f(n: u32) -> u32 { let mut i = 4294967290u32; let mut c = 0u32; while i > 5 { i = i.wrapping_add(1); c += 1; if c > n % 100 { break; } } i }");
    check("fn f(n: u32) -> u32 { let mut i = n; let mut c = 0u32; while i != 7 { i += 3; c += 1; if c > 30 { return c; } } c }");
    check("fn f(n: i64) -> i64 { let mut i = 9223372036854775800i64; let mut c = 0i64; while i > n { i += 1; c += 1; if c == 5 { i -= 10; } if c > 40 { break; } } c }");
}

#[test]
fn relations_between_variables() {
    for ty in ["u32", "i32", "u64", "i64"] {
        check(&format!("fn f(a: {ty}, b: {ty}) -> bool {{ if a < 100 && a != b {{ a.wrapping_sub(b) < 100 }} else {{ a.wrapping_sub(b) < 50 }} }}"));
        check(&format!("fn f(a: {ty}, b: {ty}) -> bool {{ if a >= b {{ a.wrapping_sub(b) >= 0 && a.wrapping_sub(b) != 0 }} else {{ a.wrapping_sub(b) >= 0 }} }}"));
        for op in ["<", "<=", "!=", ">="] {
            check(&format!("fn f(a: {ty}, b: {ty}) -> bool {{ if a {op} b {{ let m = a + (b - a) / 2; m < b }} else {{ false }} }}"));
            check(&format!("fn f(a: {ty}, b: {ty}, k: u32) -> bool {{ if a {op} b {{ let m = a + (b.wrapping_sub(a) >> (k & 1)); m < b }} else {{ false }} }}"));
            check(&format!("fn f(a: {ty}, b: {ty}) -> {ty} {{ if a {op} b {{ let m = a + b.wrapping_sub(a) / 2; m + 1 }} else {{ 3 }} }}"));
            check(&format!("fn f(a: {ty}, b: {ty}) -> bool {{ if a.wrapping_add(1) {op} b {{ a < b }} else {{ a >= b }} }}"));
            check(&format!("fn f(a: {ty}, b: {ty}) -> bool {{ if b > a + 1 {{ a {op} b }} else {{ a < b }} }}"));
        }
        for op in ["<", "<=", ">", "=="] {
            // Every answer that one comparison gives for another.
            for op2 in ["<", "<=", ">", ">=", "==", "!="] { check(&format!("fn f(a: {ty}, b: {ty}) -> i32 {{ if a {op} b {{ if b {op2} a {{ 1 }} else {{ 2 }} }} else if a {op2} b {{ 3 }} else {{ 4 }} }}")) }
        }
        for v in ["x < 1", "x >= 1", "x <= 0", "x > 7 && x < 9", "x >= 3 && x <= 3", "x + 1 == 1", "x - 1 == 0", "(x ^ 5) == 5", "!x == 0", "x & 8 == 8", "x & 8 != 8", "x & 9 == 9"] {
            check(&format!("fn f(x: {ty}) -> bool {{ {v} }}"));
            check(&format!("fn f(x: {ty}) -> i32 {{ if x < 0 || x > 20 {{ return 7; }} if {v} {{ 1 }} else {{ 2 }} }}"));
        }
    }
}

#[test]
fn panics_keep_their_order_and_place() {
    check("fn f(a: i32, b: i32) -> i32 { print!(\"x\"); let c = a + b; print!(\"y\"); let d = a / b; print!(\"z\"); c * d }");
    check("fn f(a: u32, b: u32) -> u32 { let mut i = 0; let mut s = 0; while i < a % 5 { print!(\"{i}\"); s += a - b; i += 1; } s }");
    check("fn f(a: u32, b: u32) -> u32 { let mut i = 0; let mut s = 0; while i < a % 5 { s ^= a * b; s ^= a / b; print!(\"{i}\"); s ^= a - b; i += 1; } s }");
    check("fn f(a: u32, b: u32) -> u32 { let mut i = 0; let mut s = 0; while i < a % 5 { if i == 2 { s ^= 100 / b; } i += 1; } s }");
    check("fn f(a: i32) -> i32 { assert!(a > 0); assert_eq!(a % 2, 1); assert!(a < 100); if a == 50 { panic!(\"fifty\"); } a }");
    // Two equal checks need only one, and the first reports.
    let f = best("fn f(a: u32, b: u32) -> u32 { (a + b) ^ (a + b) ^ (b + a) }", Options::default());
    assert_eq!(checks(&f), 1);
    // An unused result does not make a check unnecessary.
    let f = best("fn f(a: u32, b: u32) { let _x = a + b; let _y = a / b; }", release());
    assert_eq!(checks(&f), 1);
}

#[test]
fn casts() {
    let names = ["i32", "u32", "i64", "u64", "usize"];
    for a in names { for b in names {
        check(&format!("fn f(x: {a}) -> {b} {{ x as {b} }}"));
        for c in names { check(&format!("fn f(x: {a}) -> {c} {{ x as {b} as {c} }}")) }
        check(&format!("fn f(x: {a}, y: {a}) -> bool {{ (x as {b}) < (y as {b}) }}"));
        check(&format!("fn f(x: {a}) -> bool {{ (x as {b}) == 7 || (x as {b}) > 2147483647 }}"));
        check(&format!("fn f(x: {a}) -> bool {{ if x >= 0 && x < 100 {{ (x as {b}) < 50 }} else {{ (x as {b}) < 50 }} }}"));
    } }
    check("fn f(x: bool) -> i64 { (x as i32 - 1) as i64 * x as i64 + !x as i64 }");
}

#[test]
fn divisions() { check_divisions(false) }

#[test]
#[ignore = "subset for quick.sh"]
fn quick_divisions() { check_divisions(true) }

fn check_divisions(sample: bool) {
    let mut r = Rng(5);
    for ty in INTS {
        let mut ds: Vec<u64> = (1..=40).chain([49, 60, 64, 100, 125, 127, 128, 129, 255, 641, 1000, 1024, 3600, 10_000, 65_535, 65_537, 1_000_000_007]).collect();
        ds.extend((1..=20).map(|d: u64| d.wrapping_neg()));
        for k in 0..ty.bits() { ds.extend([1u64 << k, (1u64 << k).wrapping_sub(1), (1u64 << k).wrapping_add(1), (1u64 << k).wrapping_neg()]) }
        ds.extend((0..60).map(|_| value(&mut r, ty)));
        if sample {
            ds.truncate(8);
            ds.extend((1..=8).map(|d: u64| d.wrapping_neg()));
        }
        for d in ds {
            let d = d & common::mask(ty);
            // x / d, x % d, x % d == 0 in one function, printing each.
            let c = |i: Inst| i;
            let pos = Pos { line: 1, col: 2 };
            let bin = |op, a, b| Inst::Bin { op, ty, a: Value(a), b: Value(b), trap: true, pos };
            for known in [false, true] {
                // With `known`, the dividend is limited, which picks other formulas.
                let limit = if known { common::mask(ty) >> r.below(ty.bits() as usize) } else { common::mask(ty) };
                let f = IrFn {
                    raw_access: false, sym: SymId(0), locals: vec![ty], param_count: 1, ret: Ty::Unit, slots: vec![], promises: vec![], mixes: false, strs: vec![" ".into()], tables: vec![],
                    insts: vec![
                        c(Inst::Get(Local(0))), Inst::Const { ty, bits: limit }, bin(BinOp::And, 0, 1), Inst::Const { ty, bits: d },
                        bin(BinOp::Div, 2, 3), Inst::PrintVal { ty, a: Value(4) }, Inst::PrintStr(0),
                        bin(BinOp::Rem, 2, 3), Inst::PrintVal { ty, a: Value(7) }, Inst::PrintStr(0),
                    ],
                    blocks: vec![Block { start: 0, end: 10, term: Term::Return(None), loop_depth: 0 }],
                };
                let mut g = f.clone();
                g.insts.truncate(4);
                g.insts.extend([bin(BinOp::Rem, 2, 3), Inst::Const { ty, bits: 0 }, Inst::Cmp { op: CmpOp::Eq, ty, a: Value(4), b: Value(5) }, Inst::PrintVal { ty: Ty::Bool, a: Value(6) }]);
                g.blocks[0].end = 8;
                let mut args: Vec<Vec<u64>> = (0..12).map(|_| vec![value(&mut r, ty)]).collect();
                // Around multiples of d, where rounding goes wrong first.
                for _ in 0..8 {
                    let m = r.next().wrapping_mul(d);
                    let near = if d == 0 { 0 } else { common::mask(ty) / d * d };
                    for x in [m, near] { args.extend([-1i64, 0, 1].map(|o| vec![x.wrapping_add(o as u64) & common::mask(ty)])) }
                }
                for f in [f, g] {
                    if let Err(e) = compare(&[f], SymId(0), &args, release(), 1000) { panic!("{ty:?} by {d:#x} limit {limit:#x}: {e}") }
                }
            }
        }
    }
    // Two divisions make one, unless the product of the divisors is too large
    // for the type (the last one is too large even for i128).
    for (ty, c, d) in [("u32", 7u64, 9u64), ("u32", 65536, 65536), ("i32", 46341, 46341), ("i64", 1 << 40, 1 << 23), ("u64", 3, u64::MAX / 3), ("u64", u64::MAX, 2), ("u64", u64::MAX, u64::MAX)] {
        check(&format!("fn f(a: {ty}) -> {ty} {{ a / {c} / {d} }}"));
        check(&format!("fn f(a: {ty}) -> {ty} {{ (a | {}) / {c} / {d} }}", if ty.starts_with('u') { "!0" } else { "1" }));
    }
    // MIN / -1 and division by zero, folded and not.
    for (ty, min) in [("i32", "-2147483648"), ("i64", "-9223372036854775808")] {
        check(&format!("fn f(a: {ty}, b: {ty}) -> {ty} {{ a / b }}"));
        check(&format!("fn f(a: {ty}, b: {ty}) -> {ty} {{ a % b }}"));
        check(&format!("fn f(a: {ty}) -> {ty} {{ let m = {min}; if a == 3 {{ m / (a - 4) }} else {{ m % (a - a - 1) }} }}"));
        check(&format!("fn f(a: {ty}) -> {ty} {{ -a + a / -1 }}"));
        check(&format!("fn f(a: {ty}, b: {ty}) -> {ty} {{ if b != 0 {{ a / b }} else {{ a % b }} }}"));
        check(&format!("fn f(a: {ty}, b: {ty}) -> {ty} {{ if b > 0 {{ a / b - a % b }} else {{ 0 }} }}"));
        check(&format!("fn f(a: {ty}) -> bool {{ a % 8 == 0 || a % 8 == 3 || a % 8 == -3 || a % 7 != 0 }}"));
    }
}

#[test]
fn shifts() {
    for (ty, w) in [("i32", 32), ("u32", 32), ("i64", 64), ("u64", 64), ("usize", 64)] {
        for op in ["<<", ">>"] {
            check(&format!("fn f(a: {ty}, s: u32) -> {ty} {{ a {op} s }}"));
            check(&format!("fn f(a: {ty}, s: i64) -> {ty} {{ a {op} (s & {}) }}", w - 1));
            check(&format!("fn f(a: {ty}, s: i64) -> {ty} {{ a {op} (s & {}) }}", 2 * w - 1));
            check(&format!("#[allow(arithmetic_overflow)] fn f(a: {ty}, s: u64) -> {ty} {{ let k = {w}; if s == 1 {{ a {op} k }} else {{ a {op} (k - 1) }} }}"));
            for (x, y) in [(3, 3), (5, 3), (3, 5), (w - 1, 1), (w - 2, w - 2)] {
                for op2 in ["<<", ">>"] { check(&format!("fn f(a: {ty}) -> {ty} {{ a {op} {x} {op2} {y} }}")) }
            }
        }
    }
}

#[test]
fn checks_that_must_go() {
    no_checks("fn f(n: u64) -> u64 { let mut s = 0; let mut i = 0; while i < n { s ^= i; i += 1; if i > 99 { return s; } } s }");
    no_checks("fn f(n: i32) -> i32 { let mut s = 0; let mut i = n % 20; while i > 0 { s ^= i; i -= 1; } s }");
    no_checks("fn f(n: u32) -> u32 { let mut s = 0; let mut i = 0; while i < 100 { let mut j = i; while j < 100 { if j % 3 == n { j += 2; continue; } s ^= i * j; j += 1; } i += 1; } s }");
    no_checks("fn f(a: u32, b: u32) -> u32 { if a > b { a - b } else { b - a } }");
    no_checks("fn f(a: u64, b: u64) -> u64 { let mut lo = a; let mut hi = b; while lo < hi { let mid = lo + (hi - lo) / 2; if mid * 0 + mid % 7 == 3 { lo = mid + 1; } else { hi = mid; } } lo }");
    no_checks("fn f(x: u32) -> u32 { let mut n = x; let mut s = 0; while n > 0 { s ^= n % 10 + 48; n /= 10; } s }");
    no_checks("fn f(x: i32) -> i32 { if x > 0 && x < 1000 { x * x + 1 - x } else { 0 } }");
    no_checks("fn f(x: u64, s: u32) -> u64 { (x << (s % 64)) | (x >> (s & 63)) }");
    no_checks("fn f(a: u32, b: u32) -> u64 { a as u64 * b as u64 + a as u64 }");
    no_checks("fn f(a: u32, b: u32) -> u32 { if b == 0 { return 0; } (a / b) ^ (a % b) }");
    no_checks("fn f(b: u64, e: u64) -> u64 { let m = 1000003; let mut r = 1; let mut b = b % m; let mut e = e; while e > 0 { if e & 1 == 1 { r = r * b % m; } b = b * b % m; e >>= 1; } r }");
    // And one that must stay.
    let f = best("fn f(n: u64) -> u64 { let mut i = 0; while i <= n { i += 1; } i }", Options::default());
    assert_eq!(checks(&f), 1);
}

#[test]
fn shapes_that_must_come_out() {
    // One block, one branch per turn.
    let loop_blocks = |src: &str| { check(src); let f = best(src, release()); (f.blocks.iter().filter(|b| b.loop_depth > 0).count(), pon_opt::print(&f)) };
    for src in [
        "fn f(n: u64) -> u64 { let mut s = 0u64; let mut i = 0; while i < n % 100 { s ^= i * i; i += 1; } s }",
        "fn f(a: u64, b: u64) -> u64 { let mut a = a; let mut b = b; while b != 0 { let t = a % b; a = b; b = t; } a }",
        "fn f(a: u64, b: u64) -> u64 { if b == 0 { a } else { f(b, a % b) } }",
        "fn f(n: u64) -> u64 { let mut n = n % 30 + 1; let mut c = 0; while n != 1 { n = if n % 2 == 0 { n / 2 } else { n * 3 + 1 }; c += 1; } c }",
        "fn f(n: u64) -> u64 { let mut i = 0; loop { i += 1; if i * i > n % 1000 { break; } } i }",
    ] {
        let (n, text) = loop_blocks(src);
        assert_eq!(n, 1, "{src}\n{text}");
    }
    // Invariant work leaves the loop.
    let f = best("fn f(a: u32, b: u32, n: u32) -> u32 { let mut s = 0; let mut i = 0; while i < n { s ^= a * b + i; i += 1; } s }", Options::default());
    assert!(f.blocks.iter().filter(|b| b.loop_depth > 0).flat_map(|b| &b.nodes).all(|&v| !matches!(f.node(v).op, Op::Bin { op: BinOp::Mul, .. })), "{}", pon_opt::print(&f));
    // No division instruction for constants, no multiplication for x * 9.
    let f = best("fn f(a: u32, b: i64) -> i64 { (a / 10 + a % 7) as i64 + b / 100 + b % 9 }", release());
    assert_eq!(count(&f, |o| matches!(o, Op::DivUnchecked { .. } | Op::RemUnchecked { .. } | Op::Bin { op: BinOp::Div | BinOp::Rem, .. })), 0);
    let f = best("fn f(a: u32) -> u32 { a * 9 + a * 0 }", release());
    assert_eq!(count(&f, |o| matches!(o, Op::Bin { op: BinOp::Mul, .. })), 0);
    // Small choices become selects.
    let f = best("fn f(a: i32, b: i32) -> i32 { if a < b { a } else { b } }", release());
    assert_eq!((f.blocks.len(), count(&f, |o| matches!(o, Op::Select { .. }))), (1, 1));
    // A panic is the last block.
    let f = best("fn f(a: i32) -> i32 { assert!(a != 3); print!(\"x\"); a }", release());
    assert!(matches!(f.blocks.last().unwrap().term, T::Panic { .. }));
}

#[test]
fn inlining() {
    let src = "fn main() { print!(\"{}\", f(3)); big(1); even(7); }
fn f(x: u32) -> u32 { print!(\"in f \"); g(x) + 1 }
fn g(x: u32) -> u32 {
    assert!(x != 3);
    x }
fn big(x: u32) -> u32 { let mut y = x; BIG y }
fn even(x: u32) -> bool { if x == 0 { true } else { print!(\"e\"); odd(x - 1) } }
fn odd(x: u32) -> bool { if x == 0 { false } else { print!(\"o\"); even(x - 1) } }".replace("BIG", &"y = y.wrapping_mul(y) ^ 5; print!(\"{y}\");".repeat(40));
    let fns = front(&src);
    check_fn(&fns, 0);
    let body = |s: SymId| fns.iter().find(|f| f.sym == s);
    let r = optimize(&fns[0], &body, Options::default());
    let mut seen: Vec<SymId> = r.consulted.clone();
    seen.sort_by_key(|s| s.0);
    assert_eq!(seen, fns[1..6].iter().map(|f| f.sym).collect::<Vec<_>>(), "all were looked at, also `big`, which was rejected");
    // The panic keeps the place where it was written, and its own text.
    let (msg, loc) = r.func.blocks.iter().find_map(|b| match b.term { T::Panic { msg, loc } => Some((msg, loc)), _ => None }).unwrap();
    assert_eq!((r.func.strs[msg as usize].as_str(), loc.func, loc.pos.line), ("assertion failed: x != 3", fns[2].sym, 1));
    assert!(r.func.strs.iter().any(|s| s == "in f "));
    assert!(count(&r.func, |o| matches!(o, Op::Call { callee, .. } if *callee == fns[1].sym || *callee == fns[2].sym)) == 0);
    // Without the pass nothing is looked at.
    assert!(optimize(&fns[0], &body, Options { passes: !pass::INLINE, ..Options::default() }).consulted.is_empty());
    // A body that is missing just stays a call.
    let r = optimize(&fns[0], &|_| None, Options::default());
    assert_eq!(count(&r.func, |o| matches!(o, Op::Call { .. })), 3);

    // An address that turns out to be that of one function: a direct call, which is inlined. If it may be two, not.
    let at = |one: u32, two: Option<u32>| {
        let mut f = build::Fun::new(9, &[Ty::Bool, Ty::U32], Ty::U32);
        let at = f.local(Ty::Usize);
        let (c, a) = (f.arg(0), f.i(Inst::FnAddr(SymId(one))));
        f.set(at, a);
        if let Some(two) = two {
            f.branch(0, c, 1, 2);
            let b = f.i(Inst::FnAddr(SymId(two)));
            f.set(at, b);
            f.jump(0, 2);
        }
        let (x, at) = (f.arg(1), f.get(at));
        let r = f.i(Inst::CallAt { args: vec![x, at].into(), ret: Ty::U32 });
        f.ret(Some(r))
    };
    let g = fns[2].sym.0;
    for (f, left) in &[(at(g, None), 0), (at(g, Some(fns[3].sym.0)), 1)] {
        let r = optimize(f, &body, Options::default());
        let calls = |is: fn(&Op) -> bool| count(&r.func, is);
        assert_eq!((calls(|o| matches!(o, Op::CallAt { .. })), calls(|o| matches!(o, Op::Call { .. }))), (*left, 0), "{}", pon_opt::print(&r.func));
    }

    // Growth is limited: each level calls the next four times.
    let deep: String = (0..12).map(|i| format!("fn f{i}(x: u64) -> u64 {{ f{0}(x) ^ f{0}(x + 1) ^ f{0}(x + 2) ^ f{0}(x + 3) }}\n", i + 1)).collect::<String>() + "fn f12(x: u64) -> u64 { x * 3 }";
    let fns = front(&deep);
    let r = optimize(&fns[0], &|s| fns.iter().find(|f| f.sym == s), Options::default());
    let size = r.func.nodes.len();
    assert!(size < 2000, "{size} nodes");
    // Functions that call themselves and each other.
    check("fn f(n: u32) -> u64 { if n % 32 < 2 { n as u64 } else { f(n % 32 - 1) + f(n % 32 - 2) } }");
    check("fn f(n: u32) -> u64 { if n % 32 == 0 { return 1; } f(n % 32 - 1) * (n as u64 % 32) }");
    check("fn f(n: u32, s: u32) -> u32 { if n % 16 == 0 { return s; } f(n % 16 - 1, s + n % 16) }");
    check("fn f(n: u32, s: u32) { if n % 16 == 0 { print!(\"{s}\"); return; } f(n % 16 - 1, s ^ n) }");
    check("fn f(n: u32) -> u32 { if n % 8 == 0 { return 1; } g(n % 8 - 1) + 1 }\nfn g(n: u32) -> u32 { if n == 0 { return 2; } f(n - 1) * 2 }");
}

#[test]
fn deterministic_and_without_memory() {
    let fns = front(include_str!("../examples/kernels/grid.pon"));
    let body = |s: SymId| fns.iter().find(|f| f.sym == s);
    let all = || -> Vec<Func> { fns.iter().map(|f| optimize(f, &body, Options::default()).func).collect() };
    let first = all();
    let mut back: Vec<Func> = fns.iter().rev().map(|f| optimize(f, &body, Options::default()).func).collect();
    back.reverse();
    assert!(first == back && first == all());
}

#[test]
fn irreducible_loops() {
    // b1 and b2 jump to each other and both are entered from b0.
    let int = |v| Inst::Const { ty: Ty::U32, bits: v };
    let add = |a, b| Inst::Bin { op: BinOp::Add, ty: Ty::U32, a: Value(a), b: Value(b), trap: true, pos: Pos { line: 1, col: 1 } };
    let lt = |a, b| Inst::Cmp { op: CmpOp::Lt, ty: Ty::U32, a: Value(a), b: Value(b) };
    let l = Local(0);
    let branch = |c, t, e| Term::Branch { cond: Value(c), then: BlockId(t), els: BlockId(e) };
    let f = IrFn {
        raw_access: false, sym: SymId(0), locals: vec![Ty::U32, Ty::Bool], param_count: 2, ret: Ty::U32, slots: vec![], promises: vec![], mixes: false, strs: vec![], tables: vec![],
        insts: vec![
            Inst::Get(Local(1)),
            Inst::Get(l), int(3), add(1, 2), Inst::Set(l, Value(3)), int(50), lt(3, 5),
            Inst::Get(l), int(5), add(7, 8), Inst::Set(l, Value(9)), int(70), lt(9, 11),
            Inst::Get(l),
        ],
        blocks: vec![
            Block { start: 0, end: 1, term: branch(0, 1, 2), loop_depth: 0 },
            Block { start: 1, end: 7, term: branch(6, 2, 3), loop_depth: 1 },
            Block { start: 7, end: 13, term: branch(12, 1, 3), loop_depth: 1 },
            Block { start: 13, end: 14, term: Term::Return(Some(Value(13))), loop_depth: 0 },
        ],
    };
    check_fn(&[f.clone()], 0);
    // The whole function as a loop: a jump to the entry block, and a block
    // that branches to one place both ways.
    let mut g = f;
    g.blocks[1].term = branch(6, 0, 3);
    g.blocks[2].term = branch(12, 3, 3);
    check_fn(&[g], 0);
}

#[test]
fn kernels() {
    for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/kernels")).unwrap() {
        let fns = front(&std::fs::read_to_string(file.unwrap().path()).unwrap());
        let main = fns.last().unwrap().sym;
        for overflow_checks in [true, false] {
            for f in &fns { stages(f, &fns, Options { overflow_checks, passes: u32::MAX }).unwrap(); }
            // Long programs are only compared as far as the interpreter gets.
            compare(&fns, main, &[vec![]], Options { overflow_checks, passes: u32::MAX }, 3_000_000).unwrap_or_else(|e| panic!("{e}"));
        }
    }
}

#[test]
fn comparison_signs() {
    // Keep the two fields independent, including opposite signedness.
    let src = "fn f(x: i64, y: i64, p: u32, q: u32) -> bool {
        let a = (y < x) as i32 - (x < y) as i32;
        let c = if a == 0 { (q < p) as i32 - (p < q) as i32 } else { a };
        if c < 1 { print!(\"less or equal\"); true } else { false }
    }";
    let f = front(src);
    let mut r = Rng(37);
    let args: Vec<_> = (0..512).map(|i| {
        let x = r.next();
        let y = if i % 2 == 0 { x } else { r.next() };
        vec![x, y, r.next() & 255, r.next() & 255]
    }).collect();
    compare(&f, f[0].sym, &args, release(), 1000).unwrap();
    assert_eq!(count(&best(src, release()), |o| matches!(o, Op::Bin { op: BinOp::Sub, .. })), 0);
    check("fn f(x: f64, y: f64) -> bool { (y < x) as i32 - (x < y) as i32 == 0 }");
}

#[test]
fn nonzero_residues() {
    let mut rng = Rng(99);
    for ty in ["u8", "u16", "u32", "u64", "usize"] {
        for (d, r) in [(3, 2), (5, 1), (7, 6), (255, 254)] {
            let src = format!("fn f(x: {ty}) -> bool {{ x % {d} == {r} }}");
            let f = front(&src);
            let mask = common::mask(f[0].locals[0]);
            let mut args: Vec<_> = (0..256).map(|_| vec![rng.next() & mask]).collect();
            args.extend((0..256).map(|i| vec![mask - i]));
            compare(&f, f[0].sym, &args, release(), 1000).unwrap();
        }
    }
    check("fn f(x: u64) -> bool { x % 7 != 6 && x % 7 != 3 }");
    check("fn f(x: i32) -> bool { x % 3 == 0 || x % 3 == 1 }");
}

#[test]
fn conditional_add() {
    check("fn f(x: u64, y: u64, c: u64) -> u64 { if c > 2 { x.wrapping_add(y) } else { x } }");
    check("fn f(x: i32, y: i32, c: i32) -> i32 { if c < 5 { x } else { y + x } }");
}

#[test]
fn checked_row_and_scalar_fallback() {
    let src = "fn f(base: usize, n: usize) -> u32 { let mut a = [1u32; 12]; let mut s = 0; for i in 0..n % 16 { a[base+i] += i as u32; s ^= a[base+i]; } s }";
    check(src);
    let f = best(src, release());
    assert!(f.blocks.iter().any(|b| b.loop_depth > 0 && b.nodes.iter().any(|&v| matches!(f.node(v).op, Op::Store { .. }))
        && !b.nodes.iter().any(|&v| matches!(f.node(v).op, Op::Bounds { .. }))), "{}", pon_opt::print(&f));
    check("fn f(base: usize, n: usize) -> u32 { let mut a = [1u32; 10]; for i in 0..n % 13 { a[base+i] += a[i]; } a[3] }");
}

#[test]
fn reverse_tuple_comparison() {
    let src = "use std::cmp::Reverse; fn f(x: i64, y: u32, a: i64, b: u32, i: usize) -> usize { if Reverse((x,y)) <= Reverse((a,b)) { i+1 } else { i } }";
    check(src);
    let f = best(src, release());
    assert_eq!(count(&f, |op| matches!(op, Op::Bin { op: BinOp::Sub, .. })), 0, "{}", pon_opt::print(&f));
}

#[test]
fn packets_on_guarded_rows() {
    for ty in ["f64", "f32", "i32", "u32", "i64", "u8"] {
        let src = format!("fn f(a: &mut [{ty}], b: &[{ty}], start: usize, n: usize) {{ for i in 0..n {{ a[start+i] += b[start+i]; }} }}");
        let f = best(&src, release());
        assert!(count(&f, |op| matches!(op, Op::Vector { .. })) > 0, "{ty}\n{}", pon_opt::print(&f));
    }
    let src = "fn f(n: usize, d: usize) -> u32 { let mut a = [1u32; 24]; a[0] = 3; for i in 0..n % 19 { a[d+i] += a[i]; } a[12] }";
    let fs = front(src);
    let cases: Vec<_> = (0..=17).flat_map(|n| (0..=n).map(move |d| vec![n, d])).collect();
    compare(&fs, fs[0].sym, &cases, release(), 5000).unwrap();
}

#[test]
fn grouped_loop_after_first_element() {
    let src = "fn f(n: usize) -> u32 { let mut a = [1u32; 20]; for i in 1..n { a[i] += i as u32; } a[0] + a[2] + a[8] + a[16] }";
    let fs = front(src);
    compare(&fs, fs[0].sym, &(0..=21).map(|n| vec![n]).collect::<Vec<_>>(), release(), 5000).unwrap();
    let src = "fn f(a: &mut [f64], b: &[f64], x: f64, n: usize) { for i in 1..n { a[i] += x * b[i]; } }";
    let f = best(src, release());
    assert!(count(&f, |op| matches!(op, Op::Vector { .. })) > 0, "{}", pon_opt::print(&f));
}

#[test]
fn row_packets_preserve_scalar_order_and_float_bits() {
    let src = "fn f(n: usize, d: usize, x: f64) -> u64 { let mut a = [0.0f64; 40]; a[0] = x; a[1] = -0.0; for i in 0..n { a[i+d] = a[i] * 2.0 + a[i+d]; } let mut r = 0u64; for i in 0..40 { r ^= a[i].to_bits(); } r }";
    let fs = front(src);
    let mut cases = vec![];
    for n in 0..=17 {
        for d in 0..=n {
            for x in [0.0f64, -0.0, f64::NAN, f64::INFINITY, 1.25] {
                cases.push(vec![n, d, x.to_bits()]);
            }
        }
    }
    compare(&fs, fs[0].sym, &cases, release(), 10000).unwrap();
}
