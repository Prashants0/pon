//! Constants that a number decides between come from a table.
mod common;
use common::{compare, run_ir, run_ssa};
use tovi_ir::*;
use tovi_opt::{Options, Use, optimize_in_program_for, pass};
use tovi_ssa::{Func, Op};
use std::collections::HashMap;

fn front(src: &str) -> Vec<IrFn> {
    let items = tovi_front::scan(src).unwrap_or_else(|d| panic!("{d:?}\n{src}"));
    let mut sigs = tovi_front::Sigs::new();
    for i in &items { let s = sigs.intern(&i.name); sigs.set(s, Some(i.sig.clone())) }
    let mut funcs = items.iter().filter(|i| i.is_fn()).map(|i| match tovi_front::lower_fn(&src[i.start as usize..i.end as usize], i, &sigs) { Ok(l) => l.ir, Err(d) => panic!("{d:?}\n{src}") }).collect();
    tovi_front::complete(&mut funcs, &sigs);
    funcs
}
/// How many tables, loads and comparisons there are, after it gave the right answer for all inputs with and without this pass.
fn made(src: &str, inputs: &[u64]) -> [usize; 3] {
    let fns = front(src);
    let inputs: Vec<Vec<u64>> = inputs.iter().map(|&x| vec![x]).collect();
    let o = Options { overflow_checks: false, ..Options::default() };
    for o in [o, Options { overflow_checks: true, ..o }, Options { passes: u32::MAX & !pass::SELECT, ..o }] { compare(&fns, fns[0].sym, &inputs, o, 20_000).unwrap_or_else(|e| panic!("{e}\n{src}")); }
    let f = optimize_in_program_for(&fns[0], &|s| fns.iter().find(|f| f.sym == s), &|_| Use::default(), o, Platform::LinuxArm64).func;
    tovi_ssa::verify::verify(&f).unwrap_or_else(|e| panic!("{e}\n{src}\n{}", tovi_opt::print(&f)));
    let map = HashMap::from([(f.sym, f.clone())]);
    for a in &inputs {
        let (want, got) = (run_ir(&fns, fns[0].sym, a, false, 20_000), run_ssa(&map, f.sym, a, 20_000, &HashMap::new()));
        assert_eq!((&want.0, &want.1), (&got.0, &got.1), "{a:?}\n{src}\n{}", tovi_opt::print(&f));
    }
    let count = |f: &Func, is: fn(&Op) -> bool| f.blocks.iter().flat_map(|b| &b.nodes).filter(|v| is(&f.node(**v).op)).count();
    [f.tables.len(), count(&f, |o| matches!(o, Op::Load { .. })), count(&f, |o| matches!(o, Op::Cmp { .. }))]
}

#[test]
fn constants_from_tables() {
    let bytes: Vec<u64> = (0..256).collect();
    let small: Vec<u64> = (0..80).chain([1 << 16, u32::MAX as u64, i32::MAX as u64, 1 << 31, u32::MAX as u64 - 6, u32::MAX as u64 - 7, u32::MAX as u64 - 8]).collect();
    assert_eq!(made("fn f(x: u8) -> u64 { match x { 0 => 7, 1 => 3, 2 => 99, 3 => 5, 4 => 1 << 40, _ => 0 } }", &bytes), [1, 1, 1]);
    // Both ends of the type, holes, and numbers below 0
    assert_eq!(made("fn f(x: i8) -> i32 { match x { -128 => 7, -127 => 3, 126 => 99, 125 => 5, 127 => -4, _ => 1 } }", &bytes), [1, 1, 1]);
    assert_eq!(made("fn f(x: i32) -> i16 { match x { -7 => -7, -3 => 3, 0..=2 => 99, 4 | 6 => 5, 5 => 8, 9 => 9, _ => -1 } }", &small), [1, 1, 1]);
    assert_eq!(made("fn f(x: u32) -> f64 { match x { 40 => 0.5, 41 => 1.5, 42 => -0.0, 43 => 1e300, 44 => 5.0, _ => 0.0 } }", &small), [1, 1, 1]);
    assert_eq!(made("fn f(x: u64) -> char { match x { 60 => 'a', 61 => 'c', 62 => 'b', 63 => 'z', 64 => '-', _ => '?' } }", &small), [1, 1, 1]);
    // The number cannot be another one.
    assert_eq!(made("fn f(x: u32) -> u32 { match x % 7 { 0 => 7, 1 => 3, 2 => 99, 3 => 5, 4 => 6, 5 => 1, _ => 0 } }", &small), [1, 1, 0]);
    // All others do something else, with holes that do not and that do.
    assert_eq!(made("fn f(x: u32) -> u32 { let y = match x { 0 => 7, 1 => 3, 2 => 99, 3 => 5, 4 => 6, _ => return x * x }; y + x }", &small)[..2], [1, 1]);
    assert_eq!(made("fn f(x: u32) -> u32 { let y = match x { 0 => 7, 1 => 3, 2 => 99, 4 => 5, 5 => 6, _ => return x * x }; y + x }", &small), [1, 1, 2]);
    assert_eq!(made("fn f(x: u8) -> u32 { let (a, b) = match x { 0 => (1.5, 0u8), 3 => (2.5, 1), 4 => (0.5, 2), 9 => (5.0, 4), 12 => (6.0, 5), _ => return x as u32 * 3 }; a as u32 + b as u32 }", &bytes), [1, 2, 2]);
    assert_eq!(made("fn f(x: u32) -> u32 { let y = match x % 13 { 0 => 7, 1 => 3, 2 => 99, 4 => 5, 5 => 6, _ => return x * x }; y + x }", &small), [1, 1, 1]);
    assert_eq!(made("fn f(x: u8) -> i8 { let y: i8 = match x { 0 => 0, 1 => 1, 2 => 2, 4 => -5, 5 => 6, _ => return -(x as i8) }; y ^ 5 }", &bytes)[..2], [1, 1]);
    // Two other places
    assert_eq!(made("fn f(x: u32) -> u32 { let y = match x { 0 => 7, 1 => 3, 2 => 99, 4 => 5, 5 => 6, 3 => return x + 9, _ => return x * x }; y + x }", &small)[..2], [0, 0]);
    // Few constants between the holes
    assert_eq!(made("fn f(x: u32) -> u32 { let y = match x { 0 => 7, 2 => 3, 4 => 99, _ => return x * x }; y + x }", &small)[..2], [0, 0]);
    // Two values, and one that is the same everywhere
    assert_eq!(made("fn f(x: u8) -> u64 { let (a, b, c) = match x { 1 => (7u64, 1u8, 5u64), 2 => (3, 2, 5), 3 => (99, 9, 5), 4 => (5, 0, 5), 5 => (6, 4, 5), _ => (0, 3, 5) }; a * b as u64 + c }", &bytes), [1, 2, 1]);
    // Too few, too far from each other, or tests that are few without a table
    assert_eq!(made("fn f(x: u8) -> u64 { match x { 0 => 7, 1 => 3, _ => 0 } }", &bytes)[0], 0);
    assert_eq!(made("fn f(x: u8) -> u64 { match x { 0 => 7, 50 => 3, 100 => 9, 150 => 5, 200 => 6, 250 => 1, _ => 0 } }", &bytes)[0], 0);
    assert_eq!(made("fn f(x: u8) -> bool { matches!(x, 0 | 2 | 4 | 6 | 8 | 10) }", &bytes)[0], 0);
}
