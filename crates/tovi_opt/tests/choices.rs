//! Branches that become selects, and calls that nothing comes after.
mod common;
use common::{build::Fun, compare};
use tovi_ir::*;
use tovi_opt::{Options, optimize};
use tovi_ssa::{Func, Op, Term as End};

const U: Ty = Ty::Usize;

fn check(funcs: &[IrFn], inputs: &[Vec<u64>]) -> Func {
    let last = funcs.last().unwrap();
    for overflow_checks in [true, false] {
        compare(funcs, last.sym, inputs, Options { overflow_checks, ..Options::default() }, 100_000).unwrap_or_else(|e| panic!("{e}"));
    }
    optimize(&funcs[0], &|s| funcs.iter().find(|f| f.sym == s), Options { overflow_checks: false, ..Options::default() }).func
}
fn branches(f: &Func) -> usize { f.blocks.iter().filter(|b| matches!(b.term, End::Branch { .. })).count() }
fn count(f: &Func, is: impl Fn(&Op) -> bool) -> usize { f.blocks.iter().flat_map(|b| &b.nodes).filter(|v| is(&f.node(**v).op)).count() }

/// fn upper(p: &mut u8, by: u8) { if *p >= 97 && *p <= 122 { *p -= by } }
fn upper(promised: bool) -> IrFn {
    let mut g = Fun::new(0, &[U, Ty::U8], Ty::Unit);
    let f = &mut g;
    if promised { f.f.promises.push(Promise { param: 0, size: 1, unique: true, out: false }) }
    let (p, low) = (f.arg(0), f.c(Ty::U8, 97));
    let x = f.load(Ty::U8, p, 0);
    let c = f.cmp(CmpOp::Ge, Ty::U8, x, low);
    f.branch(0, c, 1, 3);
    let (p, high) = (f.arg(0), f.c(Ty::U8, 122));
    let x = f.load(Ty::U8, p, 0);
    let c = f.cmp(CmpOp::Le, Ty::U8, x, high);
    f.branch(0, c, 2, 3);
    let (p, by) = (f.arg(0), f.arg(1));
    let x = f.load(Ty::U8, p, 0);
    let pos = f.pos();
    let x = f.i(Inst::Bin { op: BinOp::Sub, ty: Ty::U8, a: x, b: by, trap: false, pos });
    f.store(Ty::U8, p, 0, x);
    f.jump(0, 3);
    f.ret(None)
}

#[test]
fn a_store_that_may_not_happen() {
    // fn caller(x: u64) -> u64 { let mut c = x as u8; upper(&mut c, 32); c as u64 }
    let mut g = Fun::new(1, &[Ty::U64], Ty::U64);
    let f = &mut g;
    let (s, x) = (f.slot(1, 1), f.arg(0));
    let (at, x) = (f.at(s), f.i(Inst::Cast { from: Ty::U64, to: Ty::U8, a: x }));
    f.store(Ty::U8, at, 0, x);
    let by = f.c(Ty::U8, 32);
    f.call(0, &[at, by], Ty::Unit);
    let x = f.load(Ty::U8, at, 0);
    let x = f.i(Inst::Cast { from: Ty::U8, to: Ty::U64, a: x });
    let caller = f.ret(Some(x));
    let inputs: Vec<Vec<u64>> = [0, 96, 97, 98, 122, 123, 255].map(|x| vec![x]).to_vec();
    let f = check(&[upper(true), caller.clone()], &inputs);
    assert_eq!((branches(&f), f.blocks.len()), (0, 1), "{}", tovi_opt::print(&f));
    // Without the promise it could be the address of a text, which is not to be written.
    let f = check(&[upper(false), caller], &inputs);
    assert_eq!((branches(&f), f.blocks.len()), (1, 3), "{}", tovi_opt::print(&f));
}

#[test]
fn what_was_read_may_be_gone() {
    // fn f(p: &mut u64, y: u64, c: bool) { let x = *p; *p = y; if c { *p = x + 1 } }
    let mut g = Fun::new(0, &[U, Ty::U64, Ty::Bool], Ty::Unit);
    let f = &mut g;
    f.f.promises.push(Promise { param: 0, size: 8, unique: true, out: false });
    let l = f.local(Ty::U64);
    let (p, y) = (f.arg(0), f.arg(1));
    let x = f.load(Ty::U64, p, 0);
    f.set(l, x);
    f.store(Ty::U64, p, 0, y);
    let c = f.arg(2);
    f.branch(0, c, 1, 2);
    let (p, x, one, pos) = (f.arg(0), f.get(l), f.c(Ty::U64, 1), f.pos());
    let x = f.i(Inst::Bin { op: BinOp::Add, ty: Ty::U64, a: x, b: one, trap: false, pos });
    f.store(Ty::U64, p, 0, x);
    f.jump(0, 2);
    let change = f.ret(None);
    let mut g = Fun::new(1, &[Ty::U64, Ty::Bool], Ty::U64);
    let f = &mut g;
    let s = f.slot(8, 8);
    let (at, y, c, x) = (f.at(s), f.arg(0), f.arg(1), f.c(Ty::U64, 40));
    f.store(Ty::U64, at, 0, x);
    f.call(0, &[at, y, c], Ty::Unit);
    let x = f.load(Ty::U64, at, 0);
    let funcs = [change, f.ret(Some(x))];
    for passes in [u32::MAX, !tovi_opt::pass::INLINE] {
        compare(&funcs, SymId(1), &[vec![7, 0], vec![7, 1]], Options { passes, ..Options::default() }, 1000).unwrap_or_else(|e| panic!("{e}"));
    }
}

#[test]
fn stores_to_text_stay_behind_their_test() {
    // fn caller(x: u64) { let s = " "; if s[0] == x { s[0] = 1 } }, with x never 32.
    let mut g = Fun::new(0, &[Ty::U64], Ty::Unit);
    let f = &mut g;
    let (at, x) = (f.i(Inst::StrAddr(0)), f.arg(0));
    let (y, x) = (f.load(Ty::U8, at, 0), f.i(Inst::Cast { from: Ty::U64, to: Ty::U8, a: x }));
    let c = f.cmp(CmpOp::Eq, Ty::U8, x, y);
    f.branch(0, c, 1, 2);
    let one = f.c(Ty::U8, 1);
    f.store(Ty::U8, at, 0, one);
    f.jump(0, 2);
    let f = check(&[f.ret(None)], &[vec![0], vec![33]]);
    assert_eq!(branches(&f), 1, "{}", tovi_opt::print(&f));
}

/// fn f(a, b, n) -> u64 { if (a op 5) ? (b op 7) { n + 1 } else { n } }, for every way to join the two tests.
#[test]
fn two_tests() {
    for how in 0..16 {
        let mut g = Fun::new(0, &[Ty::U64, Ty::U64, Ty::U64], Ty::U64);
        let f = &mut g;
        let (yes, no, turn) = (3, 4, how & 1 != 0);
        let (a, five) = (f.arg(0), f.c(Ty::U64, 5));
        let c = f.cmp(if how & 2 != 0 { CmpOp::Eq } else { CmpOp::Lt }, Ty::U64, a, five);
        // Go on with the second test if the first is true, or if it is false.
        let far = if turn { yes } else { no };
        if how & 4 != 0 { f.branch(0, c, 1, far) } else { f.branch(0, c, far, 1) }
        let (b, seven) = (f.arg(1), f.c(Ty::U64, 7));
        let c = f.cmp(CmpOp::Lt, Ty::U64, b, seven);
        if how & 8 != 0 { f.branch(0, c, yes, no) } else { f.branch(0, c, no, yes) }
        f.jump(0, 4);
        let (n, one, pos) = (f.arg(2), f.c(Ty::U64, 1), f.pos());
        let n = f.i(Inst::Bin { op: BinOp::Add, ty: Ty::U64, a: n, b: one, trap: false, pos });
        f.set(Local(2), n);
        f.jump(0, 4);
        let n = f.arg(2);
        let inputs: Vec<Vec<u64>> = (0..16).map(|k| vec![4 + (k & 3), 6 + (k >> 2 & 3), 10]).collect();
        let f = check(&[f.ret(Some(n))], &inputs);
        assert_eq!((branches(&f), count(&f, |o| matches!(o, Op::Select { .. }))), (0, 1), "{how} {}", tovi_opt::print(&f));
    }
}

/// if a { if b { n + 1 } else { n } } else { n }, and with the inner sides changed over.
#[test]
fn one_select_for_two() {
    for turn in [false, true] {
        let mut g = Fun::new(0, &[Ty::Bool, Ty::Bool, Ty::U64], Ty::U64);
        let f = &mut g;
        let a = f.arg(0);
        f.branch(0, a, 1, 4);
        let b = f.arg(1);
        if turn { f.branch(0, b, 3, 2) } else { f.branch(0, b, 2, 3) }
        let (n, one, pos) = (f.arg(2), f.c(Ty::U64, 1), f.pos());
        let n = f.i(Inst::Bin { op: BinOp::Add, ty: Ty::U64, a: n, b: one, trap: false, pos });
        f.set(Local(2), n);
        f.jump(0, 3);
        f.jump(0, 4);
        let n = f.arg(2);
        let inputs: Vec<Vec<u64>> = (0..4).map(|k| vec![k & 1, k >> 1, 10]).collect();
        let f = check(&[f.ret(Some(n))], &inputs);
        assert_eq!((branches(&f), count(&f, |o| matches!(o, Op::Select { .. }))), (0, 1), "{}", tovi_opt::print(&f));
    }
}

#[test]
fn nothing_follows_a_call_that_never_returns() {
    // fn stop() { panic } fn f(n: u64) -> u64 { if n > 3 { stop() } n }
    let mut g = Fun::new(1, &[], Ty::Unit);
    let (at, len, pos) = (g.i(Inst::StrAddr(1)), g.u(4), g.pos());
    g.i(Inst::PanicBytes { addr: at, len, pos });
    g.end(0, Term::Unreachable);
    let stop = g.f.clone();
    let mut g = Fun::new(0, &[Ty::U64], Ty::U64);
    let f = &mut g;
    let (n, three) = (f.arg(0), f.c(Ty::U64, 3));
    let c = f.cmp(CmpOp::Gt, Ty::U64, n, three);
    f.branch(0, c, 1, 2);
    f.call(1, &[], Ty::Unit);
    f.jump(0, 2);
    let n = f.arg(0);
    let funcs = [f.ret(Some(n)), stop];
    compare(&funcs, SymId(0), &[vec![2], vec![3], vec![4]], Options::default(), 1000).unwrap_or_else(|e| panic!("{e}"));
    let o = optimize(&funcs[0], &|s| funcs.iter().find(|f| f.sym == s), Options::default());
    let last = o.func.blocks.last().unwrap();
    assert!(last.term == End::Unreachable && last.nodes.len() == 1, "{}", tovi_opt::print(&o.func));
    assert_eq!(o.consulted, [SymId(1)]);
}

/// A vector that was just pushed to is not empty, so a loop over it needs no check.
#[test]
fn one_more_is_not_zero() {
    // fn f(n: usize) -> usize { let len = n + 1; let (mut i, mut s) = (0, 0); while i < len { check(i, len); s ^= i; i += 1 } s }, wrapping
    let mut g = Fun::new(0, &[U], U);
    let f = &mut g;
    let (len, i, s) = (f.local(U), f.local(U), f.local(U));
    let (n, one, pos) = (f.arg(0), f.u(1), f.pos());
    let n = f.i(Inst::Bin { op: BinOp::Add, ty: U, a: n, b: one, trap: false, pos });
    f.set(len, n);
    let zero = f.u(0);
    f.set(i, zero);
    f.set(s, zero);
    f.jump(0, 1);
    f.head(i, |f| f.get(len), 2, 3);
    let (x, n, pos) = (f.get(i), f.get(len), f.pos());
    f.i(Inst::Bounds { index: x, len: n, pos });
    let y = f.get(s);
    let y = f.bin(BinOp::Xor, U, x, y);
    f.set(s, y);
    f.next(i, 1);
    let s = f.get(s);
    let f = check(&[f.ret(Some(s))], &[vec![0], vec![1], vec![9], vec![u64::MAX]]);
    assert_eq!(count(&f, |o| matches!(o, Op::Bounds { .. })), 0, "{}", tovi_opt::print(&f));
}
