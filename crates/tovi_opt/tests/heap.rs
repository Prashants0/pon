//! Vectors: three words, an address, a capacity and a length, with the
//! elements on the heap. What loops over them must not do again at each turn.
mod common;
use common::{build::Fun, compare};
use tovi_ir::*;
use tovi_opt::{Options, optimize};
use tovi_ssa::{Func, Op};

const U: Ty = Ty::Usize;
const GROW: u32 = 9;

/// Where the words are: in locals, or at an address and an offset.
#[derive(Clone, Copy)]
enum Words { Own([Local; 3]), At(Local, i32) }

fn word(f: &mut Fun, w: Words, k: usize) -> Value {
    match w { Words::Own(l) => f.get(l[k]), Words::At(l, o) => { let a = f.get(l); f.load(U, a, o + k as i32 * 8) } }
}
fn set_word(f: &mut Fun, w: Words, k: usize, a: Value) {
    match w { Words::Own(l) => f.set(l[k], a), Words::At(l, o) => { let p = f.get(l); f.store(U, p, o + k as i32 * 8, a) } }
}
fn empty(f: &mut Fun) -> Words {
    let w = Words::Own([f.local(U), f.local(U), f.local(U)]);
    for k in 0..3 { let zero = f.u(0); set_word(f, w, k, zero) }
    w
}
/// Address of element `i`, checked.
fn at(f: &mut Fun, w: Words, i: Local, size: u32) -> Value {
    let (i, n) = (f.get(i), word(f, w, 2));
    let pos = f.pos();
    f.i(Inst::Bounds { index: i, len: n, pos });
    let base = word(f, w, 0);
    place(f, base, i, size)
}
fn place(f: &mut Fun, base: Value, i: Value, size: u32) -> Value {
    let (k, pos) = (f.u(size as u64), f.pos());
    let o = f.i(Inst::Bin { op: BinOp::Mul, ty: U, a: i, b: k, trap: false, pos });
    f.i(Inst::Bin { op: BinOp::Add, ty: U, a: base, b: o, trap: false, pos })
}
/// Uses the two blocks after the current one.
fn push(f: &mut Fun, depth: u32, w: Words, ty: Ty, a: Local) {
    let (len, cap) = (word(f, w, 2), word(f, w, 1));
    let full = f.cmp(CmpOp::Eq, U, len, cap);
    let b = f.f.blocks.len() as u32;
    f.branch(depth, full, b + 1, b + 2);
    let (cap, one) = (word(f, w, 1), f.u(1));
    let (twice, pos) = (f.bin(BinOp::Add, U, cap, cap), f.pos());
    let cap = f.i(Inst::Bin { op: BinOp::Or, ty: U, a: twice, b: one, trap: false, pos });
    let (old, size) = (word(f, w, 0), f.u(ty.size() as u64));
    let new = f.call(GROW, &[old, cap, size], U);
    set_word(f, w, 0, new);
    set_word(f, w, 1, cap);
    f.jump(depth, b + 2);
    let (base, len) = (word(f, w, 0), word(f, w, 2));
    let (p, a) = (place(f, base, len, ty.size()), f.get(a));
    f.store(ty, p, 0, a);
    let one = f.u(1);
    let len = f.bin(BinOp::Add, U, len, one);
    set_word(f, w, 2, len);
}
/// fn grow(old: usize, cap: usize, size: usize) -> usize, too long to inline.
fn grow() -> IrFn {
    let mut g = Fun::new(GROW, &[U; 3], U);
    let f = &mut g;
    let (cap, size) = (f.arg(1), f.arg(2));
    let bytes = f.bin(BinOp::Mul, U, cap, size);
    let (old, zero) = (f.arg(0), f.u(0));
    let p = f.i(Inst::CallC { f: CFn::Realloc, args: vec![old, bytes] });
    let bad = f.cmp(CmpOp::Eq, U, p, zero);
    f.branch(0, bad, 1, 2);
    for _ in 0..12 { f.i(Inst::PrintStr(1)); }
    f.end(0, Term::Panic { msg: 1, pos: Pos::default() });
    f.ret(Some(p))
}

/// Same results after every pass; then the function in question.
fn check(funcs: &[IrFn], most: u64) -> Func {
    let last = funcs.last().unwrap();
    let inputs: Vec<Vec<u64>> = (0..=most).map(|n| vec![n]).collect();
    for overflow_checks in [true, false] {
        compare(funcs, last.sym, &inputs, Options { overflow_checks, ..Options::default() }, 100_000).unwrap_or_else(|e| panic!("{e}"));
    }
    optimize(&funcs[funcs.len() - if funcs.len() > 2 { 2 } else { 1 }], &|s| funcs.iter().find(|f| f.sym == s), Options { overflow_checks: false, ..Options::default() }).func
}
/// How many loads, stores and checks are in the innermost loops.
fn inner(f: &Func) -> (usize, usize, usize) {
    let depth = f.blocks.iter().map(|b| b.loop_depth).max().unwrap();
    let count = |is: fn(&Op) -> bool| f.blocks.iter().filter(|b| b.loop_depth == depth).flat_map(|b| &b.nodes).filter(|v| is(&f.node(**v).op)).count();
    (count(|o| matches!(o, Op::Load { .. })), count(|o| matches!(o, Op::Store { .. })), count(|o| matches!(o, Op::Bounds { .. })))
}
/// `while i < v.len() { sum += v[i]; i += 1 }` after the current block, which it ends.
fn sum(f: &mut Fun, v: Words, ty: Ty) -> Local {
    let (i, s) = (f.local(U), f.local(ty));
    let (zero, first) = (f.u(0), f.c(ty, 0));
    f.set(i, zero);
    f.set(s, first);
    let b = f.f.blocks.len() as u32;
    f.jump(0, b + 1);
    f.head(i, |f| word(f, v, 2), b + 2, b + 3);
    let a = at(f, v, i, ty.size());
    let (x, y) = (f.load(ty, a, 0), f.get(s));
    let x = f.bin(BinOp::Add, ty, x, y);
    f.set(s, x);
    f.next(i, b + 1);
    s
}

#[test]
fn push_and_sum() {
    let mut g = Fun::new(0, &[U], Ty::U64);
    let f = &mut g;
    let v = empty(f);
    let (i, x) = (f.local(U), f.local(Ty::U64));
    let zero = f.u(0);
    f.set(i, zero);
    f.jump(0, 1);
    f.head(i, |f| f.arg(0), 2, 5);
    let a = f.get(i);
    let a = f.i(Inst::Cast { from: U, to: Ty::U64, a });
    f.set(x, a);
    push(f, 1, v, Ty::U64, x);
    f.next(i, 1);
    let s = sum(f, v, Ty::U64);
    let p = word(f, v, 0);
    f.i(Inst::CallC { f: CFn::Free, args: vec![p] });
    let s = f.get(s);
    let f = check(&[grow(), g.ret(Some(s))], 20);
    assert_eq!(inner(&f), (1, 1, 0), "{}", tovi_opt::print(&f));
}

/// A struct { sum: u64, data: Vec<u64> } behind `&mut self`.
fn caller(method: u32, sum_at: i32) -> IrFn {
    let mut g = Fun::new(8, &[U], Ty::U64);
    let f = &mut g;
    let (me, i, x) = (f.slot(32, 8), f.local(U), f.local(Ty::U64));
    let me = f.at(me);
    let zero = f.u(0);
    let l = f.local(U);
    f.set(l, me);
    let v = Words::At(l, 8);
    for k in 0..3 { set_word(f, v, k, zero) }
    let z = f.c(Ty::U64, 5);
    f.store(Ty::U64, me, 0, z);
    f.set(i, zero);
    f.jump(0, 1);
    f.head(i, |f| f.arg(0), 2, 5);
    let a = f.get(i);
    let a = f.i(Inst::Cast { from: U, to: Ty::U64, a });
    f.set(x, a);
    push(f, 1, v, Ty::U64, x);
    f.next(i, 1);
    let (me, n) = (f.get(l), f.arg(0));
    f.call(method, &[me, n], Ty::Unit);
    let (me, len) = (f.get(l), word(f, v, 2));
    let (s, len) = (f.load(Ty::U64, me, sum_at), f.i(Inst::Cast { from: U, to: Ty::U64, a: len }));
    let s = f.bin(BinOp::Xor, Ty::U64, s, len);
    f.ret(Some(s))
}

#[test]
fn sum_through_self() {
    // self.sum += self.data[i]; self.data[i] = self.sum;
    let mut g = Fun::new(0, &[U, U], Ty::Unit);
    let f = &mut g;
    f.f.promises.push(Promise { param: 0, size: 32, unique: true, out: false });
    let i = f.local(U);
    let v = Words::At(Local(0), 8);
    let zero = f.u(0);
    f.set(i, zero);
    f.jump(0, 1);
    f.head(i, |f| word(f, v, 2), 2, 3);
    let a = at(f, v, i, 8);
    let (x, me) = (f.load(Ty::U64, a, 0), f.arg(0));
    let s = f.load(Ty::U64, me, 0);
    let s = f.bin(BinOp::Add, Ty::U64, s, x);
    f.store(Ty::U64, me, 0, s);
    let a = at(f, v, i, 8);
    f.store(Ty::U64, a, 0, s);
    f.next(i, 1);
    let method = g.ret(None);
    let f = check(&[grow(), method, caller(0, 0)], 20);
    assert_eq!(inner(&f), (1, 1, 0), "{}", tovi_opt::print(&f));
}

#[test]
fn push_through_self() {
    let mut g = Fun::new(0, &[U, U], Ty::Unit);
    let f = &mut g;
    f.f.promises.push(Promise { param: 0, size: 32, unique: true, out: false });
    let (i, x) = (f.local(U), f.local(Ty::U64));
    let v = Words::At(Local(0), 8);
    let zero = f.u(0);
    f.set(i, zero);
    f.jump(0, 1);
    f.head(i, |f| f.arg(1), 2, 5);
    let a = f.get(i);
    let a = f.i(Inst::Cast { from: U, to: Ty::U64, a });
    f.set(x, a);
    push(f, 1, v, Ty::U64, x);
    f.next(i, 1);
    let method = g.ret(None);
    let f = check(&[grow(), method, caller(0, 0)], 20);
    assert_eq!(inner(&f), (0, 1, 0), "{}", tovi_opt::print(&f));
}

/// Vec<Vec<f64>> of n rows and columns: fill it, square it, add up the result.
#[test]
fn matrix() {
    let mut g = Fun::new(0, &[U], Ty::F64);
    let f = &mut g;
    let (i, j, k, x) = (f.local(U), f.local(U), f.local(U), f.local(Ty::F64));
    let (a, c) = (empty(f), empty(f));
    let row = f.local(U);
    for m in [a, c] {
        // A vector of n vectors of n numbers.
        let (n, size) = (f.arg(0), f.u(24));
        let p = f.i(Inst::CallC { f: CFn::Calloc, args: vec![n, size] });
        set_word(f, m, 0, p);
        set_word(f, m, 1, n);
        set_word(f, m, 2, n);
        let zero = f.u(0);
        f.set(i, zero);
        let b = f.f.blocks.len() as u32;
        f.jump(0, b + 1);
        f.head(i, |f| f.arg(0), b + 2, b + 6);
        let r = at(f, m, i, 24);
        f.set(row, r);
        let (n, size) = (f.arg(0), f.u(8));
        let p = f.i(Inst::CallC { f: CFn::Calloc, args: vec![n, size] });
        let r = Words::At(row, 0);
        set_word(f, r, 0, p);
        set_word(f, r, 1, n);
        set_word(f, r, 2, n);
        let zero = f.u(0);
        f.set(j, zero);
        f.jump(1, b + 3);
        let (y, n) = (f.get(j), f.arg(0));
        let cond = f.cmp(CmpOp::Lt, U, y, n);
        f.branch(2, cond, b + 4, b + 5);
        let r = at(f, m, i, 24);
        f.set(row, r);
        let p = at(f, r_(row), j, 8);
        let (y, z) = (f.get(i), f.get(j));
        let y = f.bin(BinOp::Add, U, y, z);
        let y = f.i(Inst::Cast { from: U, to: Ty::F64, a: y });
        f.store(Ty::F64, p, 0, y);
        let (y, one) = (f.get(j), f.u(1));
        let y = f.bin(BinOp::Add, U, y, one);
        f.set(j, y);
        f.jump(2, b + 3);
        f.next(i, b + 1);
    }
    // c[i][j] += a[i][k] * a[k][j], in the order i, j, k.
    let zero = f.u(0);
    f.set(i, zero);
    let b = f.f.blocks.len() as u32;
    let step = |f: &mut Fun, l: Local, depth: u32, head: u32| { let (y, one) = (f.get(l), f.u(1)); let y = f.bin(BinOp::Add, U, y, one); f.set(l, y); f.jump(depth, head) };
    let test = |f: &mut Fun, l: Local, depth: u32, body: u32, exit: u32| { let (y, n) = (f.get(l), f.arg(0)); let c = f.cmp(CmpOp::Lt, U, y, n); f.branch(depth, c, body, exit) };
    f.jump(0, b + 1);
    test(f, i, 1, b + 2, b + 9);
    let zero = f.u(0);
    f.set(j, zero);
    f.jump(1, b + 3);
    test(f, j, 2, b + 4, b + 8);
    let zero = f.u(0);
    f.set(k, zero);
    f.jump(2, b + 5);
    test(f, k, 3, b + 6, b + 7);
    let element = |f: &mut Fun, m: Words, i: Local, j: Local| { let r = at(f, m, i, 24); f.set(row, r); at(f, r_(row), j, 8) };
    let (p, q) = (element(f, a, i, k), element(f, a, k, j));
    let (y, z) = (f.load(Ty::F64, p, 0), f.load(Ty::F64, q, 0));
    let y = f.bin(BinOp::Mul, Ty::F64, y, z);
    let p = element(f, c, i, j);
    let z = f.load(Ty::F64, p, 0);
    let y = f.bin(BinOp::Add, Ty::F64, z, y);
    f.store(Ty::F64, p, 0, y);
    step(f, k, 3, b + 5);
    step(f, j, 2, b + 3);
    step(f, i, 1, b + 1);
    let n = f.arg(0);
    let (one, zero) = (f.u(1), f.d(0.0));
    f.set(x, zero);
    let some = f.cmp(CmpOp::Ge, U, n, one);
    let b = f.f.blocks.len() as u32;
    f.branch(0, some, b + 1, b + 2);
    // The last element.
    let last = f.bin(BinOp::Sub, U, n, one);
    f.set(k, last);
    let p = element(f, c, k, k);
    let y = f.load(Ty::F64, p, 0);
    f.set(x, y);
    f.jump(0, b + 2);
    let y = f.get(x);
    let f = check(&[grow(), g.ret(Some(y))], 4);
    // The row of `b` changes with k, and is read and checked: address, length and number.
    // The rows of `a` and `c` do not, but `c[i][j]` could be one of the numbers read.
    assert_eq!(inner(&f), (5, 1, 2), "{}", tovi_opt::print(&f));
}
fn r_(row: Local) -> Words { Words::At(row, 0) }

/// Addresses that a function keeps, in every way it can.
#[test]
fn kept_addresses() {
    // fn keep(p: *u64, at: *usize) -> usize { *at = p + 8; p } and one that passes both on.
    for how in 0..3 {
        let mut g = Fun::new(1, &[U, U], U);
        let f = &mut g;
        let (p, at, eight) = (f.arg(0), f.arg(1), f.u(8));
        let next = f.bin(BinOp::Add, U, p, eight);
        let kept = if how == 0 { next } else { eight };
        f.store(U, at, 0, kept);
        for _ in 0..12 { f.i(Inst::PrintStr(1)); }
        let r = if how == 1 { next } else { eight };
        let keep = g.ret(Some(r));
        let mut g = Fun::new(2, &[U, U], U);
        let f = &mut g;
        let (p, at) = (f.arg(0), f.arg(1));
        for _ in 0..12 { f.i(Inst::PrintStr(1)); }
        let r = f.call(1, &[p, at], U);
        let pass = g.ret(Some(r));
        let mut g = Fun::new(0, &[U], Ty::U64);
        let f = &mut g;
        let (a, b) = (f.slot(16, 8), f.slot(8, 8));
        let (a, b, n) = (f.at(a), f.at(b), f.arg(0));
        let n = f.i(Inst::Cast { from: U, to: Ty::U64, a: n });
        for k in 0..2 { f.store(Ty::U64, a, k * 8, n) }
        let r = f.call(2, &[a, b], U);
        let x = f.load(Ty::U64, a, 8);
        let q = f.load(U, b, 0);
        if how < 2 {
            let five = f.c(Ty::U64, 5);
            f.store(Ty::U64, if how == 0 { q } else { r }, 0, five);
        }
        let y = f.load(Ty::U64, a, 8);
        let v = f.bin(BinOp::Xor, Ty::U64, x, y);
        let funcs = [keep, pass, g.ret(Some(v))];
        compare(&funcs, SymId(0), &[vec![1], vec![5]], Options::default(), 10_000).unwrap_or_else(|e| panic!("{e}"));
        // If nothing is kept, the second load cannot find anything else.
        let f = optimize(&funcs[2], &|s| funcs.iter().find(|f| f.sym == s), Options::default()).func;
        assert_eq!(f.blocks[0].nodes.iter().filter(|v| matches!(f.node(**v).op, Op::Load { off: 8, .. })).count(), if how < 2 { 2 } else { 0 }, "{}", tovi_opt::print(&f));
    }
}

/// A place that changes its type and back again.
#[test]
fn places_change_type() {
    let mut g = Fun::new(0, &[U], Ty::U64);
    let f = &mut g;
    let (n, size) = (f.arg(0), f.u(8));
    let p = f.i(Inst::CallC { f: CFn::Malloc, args: vec![size] });
    let x = f.i(Inst::Cast { from: U, to: Ty::U64, a: n });
    f.store(Ty::U64, p, 0, x);
    let one = f.u(1);
    f.store(U, p, 0, one);
    f.store(Ty::U64, p, 0, x);
    // Not a load, which would be given the value at once.
    f.i(Inst::PrintBytes { addr: p, len: size });
    let v = f.load(Ty::U64, p, 0);
    let f = g.ret(Some(v));
    compare(&[f], SymId(0), &[vec![7]], Options { passes: !tovi_opt::pass::PROMOTE, ..Options::default() }, 1000).unwrap_or_else(|e| panic!("{e}"));
}
