//! Structs, arrays and slices, as the front end will write them: what must
//! disappear, and what must stay. Every function also runs on many inputs with
//! each pass alone.
mod common;
use common::{build::Fun, compare, random::{Rng, value}};
use tovi_ir::*;
use tovi_opt::{Options, optimize, pass};
use tovi_ssa::{Func, Op};

fn best(fns: &[IrFn], overflow_checks: bool) -> Func {
    let last = fns.last().unwrap();
    let f = optimize(last, &|s| fns.iter().find(|f| f.sym == s), Options { overflow_checks, ..Options::default() }).func;
    tovi_ssa::verify::verify(&f).unwrap();
    f
}
/// Run the last function, whose parameters are values, with each pass alone.
fn check(fns: &[IrFn]) {
    let f = fns.last().unwrap();
    let mut r = Rng(3);
    let params = &f.locals[..f.param_count as usize];
    let mut args: Vec<Vec<u64>> = (0..12).map(|n| params.iter().map(|&t| match t { Ty::F64 => value(&mut r, t), Ty::Bool => n & 1, _ => n }).collect()).collect();
    args.extend((0..12).map(|_| params.iter().map(|&t| value(&mut r, t)).collect::<Vec<u64>>()));
    for passes in pass::ALL.iter().flat_map(|p| [p.0, !p.0]).chain([0, u32::MAX, pass::INLINE | pass::PROMOTE, pass::SIMPLIFY | pass::MEMORY]) {
        for overflow_checks in [true, false] {
            if let Err(e) = compare(fns, f.sym, &args, Options { overflow_checks, passes }, 20_000) { panic!("passes {passes:#x} checks {overflow_checks}: {e}") }
        }
    }
}
fn count(f: &Func, in_loop: bool, p: impl Fn(&Op) -> bool) -> usize {
    f.blocks.iter().filter(|b| !in_loop || b.loop_depth > 0).flat_map(|b| &b.nodes).filter(|&&v| p(&f.node(v).op)).count()
}
fn memory(o: &Op) -> bool { matches!(o, Op::Load { .. } | Op::Store { .. } | Op::Copy { .. } | Op::SlotAddr(_)) }
fn load(o: &Op) -> bool { matches!(o, Op::Load { .. }) }
fn store(o: &Op) -> bool { matches!(o, Op::Store { .. } | Op::Copy { .. }) }
fn bounds(o: &Op) -> bool { matches!(o, Op::Bounds { .. }) }

/// struct P { x: f64, y: f64, n: u32, on: bool }
const P: u32 = 24;
/// fn step(&mut self, by: &P) { self.x += by.x * 0.5; self.y -= self.x; self.n += 1; if self.on { self.y = self.x } }
fn step() -> IrFn {
    let mut f = Fun::new(0, &[Ty::Usize, Ty::Usize], Ty::Unit);
    let (s, o) = (f.arg(0), f.arg(1));
    let (x, d, half) = (f.load(Ty::F64, s, 0), f.load(Ty::F64, o, 0), f.d(0.5));
    let d = f.bin(BinOp::Mul, Ty::F64, d, half);
    let x = f.bin(BinOp::Add, Ty::F64, x, d);
    f.store(Ty::F64, s, 0, x);
    let (x, y) = (f.load(Ty::F64, s, 0), f.load(Ty::F64, s, 8));
    let y = f.bin(BinOp::Sub, Ty::F64, y, x);
    f.store(Ty::F64, s, 8, y);
    let (n, one) = (f.load(Ty::U32, s, 16), f.c(Ty::U32, 1));
    let n = f.bin(BinOp::Add, Ty::U32, n, one);
    f.store(Ty::U32, s, 16, n);
    let on = f.load(Ty::Bool, s, 20);
    f.branch(0, on, 1, 2);
    let s = f.arg(0);
    let x = f.load(Ty::F64, s, 0);
    f.store(Ty::F64, s, 8, x);
    f.jump(0, 2);
    f.ret(None)
}
/// fn new(x: f64) -> P, by address.
fn new() -> IrFn {
    let mut f = Fun::new(1, &[Ty::Usize, Ty::F64], Ty::Unit);
    let (to, x, y, n, on) = (f.arg(0), f.arg(1), f.d(1.5), f.c(Ty::U32, 0), f.c(Ty::Bool, 0));
    f.store(Ty::F64, to, 0, x);
    f.store(Ty::F64, to, 8, y);
    f.store(Ty::U32, to, 16, n);
    f.store(Ty::Bool, to, 20, on);
    f.ret(None)
}
/// let mut p = P::new(x); let mut i = 0; while i < n { let q = P::new(1.0); p.step(&q); i += 1 }; print p.n; p.y
fn walk() -> IrFn {
    let mut f = Fun::new(2, &[Ty::Usize, Ty::F64], Ty::F64);
    let (p, made, q, i) = (f.slot(P, 8), f.slot(P, 8), f.slot(P, 8), f.local(Ty::Usize));
    let (to, x) = (f.at(made), f.arg(1));
    f.call(1, &[to, x], Ty::Unit);
    let (to, from, zero) = (f.at(p), f.at(made), f.u(0));
    f.copy(to, from, P);
    f.set(i, zero);
    f.jump(0, 1);
    f.head(i, |f| f.arg(0), 2, 3);
    let (to, one) = (f.at(q), f.d(1.0));
    f.call(1, &[to, one], Ty::Unit);
    let (p_, q_) = (f.at(p), f.at(q));
    f.call(0, &[p_, q_], Ty::Unit);
    f.next(i, 1);
    let p = f.at(p);
    let (n, y) = (f.load(Ty::U32, p, 16), f.load(Ty::F64, p, 8));
    f.i(Inst::PrintVal { ty: Ty::U32, a: n });
    f.ret(Some(y))
}

#[test]
fn small_structs_become_values() {
    let fns = [step(), new(), walk()];
    check(&fns);
    for checks in [true, false] {
        let f = best(&fns, checks);
        assert_eq!((count(&f, false, memory), count(&f, false, |o| matches!(o, Op::Call { .. })), f.slots.len()), (0, 0, 0), "{}", tovi_opt::print(&f));
    }
}

/// fn sum(a: &[ty]) -> ty { let mut s = 0; let mut i = 0; while i < a.len() { s += a[i]; i += 1 } s }
fn sum(ty: Ty) -> IrFn {
    let mut f = Fun::new(0, &[Ty::Usize, Ty::Usize], ty);
    let (s, i) = (f.local(ty), f.local(Ty::Usize));
    let (zero, first) = (f.u(0), f.c(ty, 0));
    f.set(i, zero);
    f.set(s, first);
    f.jump(0, 1);
    f.head(i, |f| f.arg(1), 2, 3);
    let (a, x, n) = (f.arg(0), f.get(i), f.arg(1));
    let e = f.element(a, x, n, ty.size() as u64);
    let (v, old) = (f.load(ty, e, 0), f.get(s));
    let new = f.bin(BinOp::Add, ty, old, v);
    f.set(s, new);
    f.next(i, 1);
    let s = f.get(s);
    f.ret(Some(s))
}

#[test]
fn array_sums() {
    for ty in [Ty::F64, Ty::I32, Ty::U8] {
        // let mut a = [k; 10]; a[n % 10] = 3; sum(&a[..n])
        let mut f = Fun::new(1, &[Ty::Usize], ty);
        let a = f.slot(10 * ty.size(), ty.size());
        for i in 0..10 { let (at, v) = (f.at(a), f.c(ty, i + 1)); f.store(ty, at, (i as u32 * ty.size()) as i32, v) }
        let (at, i, ten) = (f.at(a), f.arg(0), f.u(10));
        let i = f.bin(BinOp::Rem, Ty::Usize, i, ten);
        let e = f.element(at, i, ten, ty.size() as u64);
        let v = f.c(ty, 3);
        f.store(ty, e, 0, v);
        let s = f.call(0, &[at, i], ty);
        let fns = [sum(ty), f.ret(Some(s))];
        check(&fns);
        for fns in [&fns[..1], &fns[..]] {
            let f = best(fns, true);
            assert_eq!((count(&f, true, load), count(&f, false, bounds), count(&f, true, store)), (1, 0, 0), "{}", tovi_opt::print(&f));
            assert_eq!(f.blocks.iter().filter(|b| b.loop_depth > 0).count(), 1, "{}", tovi_opt::print(&f));
        }
    }
}

/// A stack machine in a struct: { stack: [u64; 8] at 0, top: usize at 64 }.
#[test]
fn fields_next_to_an_array_become_values() {
    let mut push = Fun::new(0, &[Ty::Usize, Ty::U64], Ty::Unit);
    let f = &mut push;
    let (s, v, eight) = (f.arg(0), f.arg(1), f.u(8));
    let top = f.load(Ty::Usize, s, 64);
    let e = f.element(s, top, eight, 8);
    f.store(Ty::U64, e, 0, v);
    let (top, one) = (f.load(Ty::Usize, s, 64), f.u(1));
    let top = f.bin(BinOp::Add, Ty::Usize, top, one);
    f.store(Ty::Usize, s, 64, top);
    let push = f.ret(None);
    let mut pop = Fun::new(1, &[Ty::Usize], Ty::U64);
    let f = &mut pop;
    let (s, one) = (f.arg(0), f.u(1));
    let top = f.load(Ty::Usize, s, 64);
    let top = f.bin(BinOp::Sub, Ty::Usize, top, one);
    f.store(Ty::Usize, s, 64, top);
    let (top, eight) = (f.load(Ty::Usize, s, 64), f.u(8));
    let e = f.element(s, top, eight, 8);
    let v = f.load(Ty::U64, e, 0);
    let pop = f.ret(Some(v));
    let mut main = Fun::new(2, &[Ty::Usize], Ty::U64);
    let f = &mut main;
    let (vm, i) = (f.slot(72, 8), f.local(Ty::Usize));
    let zero = f.u(0);
    let s = f.at(vm);
    f.store(Ty::Usize, s, 64, zero);
    f.set(i, zero);
    let x = f.c(Ty::U64, 0);
    f.call(0, &[s, x], Ty::Unit);
    f.jump(0, 1);
    f.head(i, |f| f.arg(0), 2, 3);
    let (s, x) = (f.at(vm), f.get(i));
    let x = f.i(Inst::Cast { from: Ty::Usize, to: Ty::U64, a: x });
    f.call(0, &[s, x], Ty::Unit);
    let (a, b) = (f.call(1, &[s], Ty::U64), f.call(1, &[s], Ty::U64));
    let v = f.bin(BinOp::Xor, Ty::U64, a, b);
    f.call(0, &[s, v], Ty::Unit);
    f.next(i, 1);
    let s = f.at(vm);
    let v = f.call(1, &[s], Ty::U64);
    let fns = [push, pop, f.ret(Some(v))];
    check(&fns);
    let f = best(&fns, true);
    assert_eq!(count(&f, false, |o| matches!(o, Op::Load { off: 64, .. } | Op::Store { off: 64, .. })), 0, "{}", tovi_opt::print(&f));
}

/// struct M { data: [u64; 4] at 0, at: usize at 32, acc: u64 at 40 }
/// fn run(&mut self, n: usize) { while self.at < n { self.acc ^= self.data[self.at % 4]; self.at += 1 } }
#[test]
fn fields_are_carried_through_a_loop() {
    let mut run = Fun::new(0, &[Ty::Usize, Ty::Usize], Ty::Unit);
    let f = &mut run;
    f.jump(0, 1);
    let (s, n) = (f.arg(0), f.arg(1));
    let at = f.load(Ty::Usize, s, 32);
    let c = f.cmp(CmpOp::Lt, Ty::Usize, at, n);
    f.branch(1, c, 2, 3);
    let (s, four, one) = (f.arg(0), f.u(4), f.u(1));
    let (acc, at) = (f.load(Ty::U64, s, 40), f.load(Ty::Usize, s, 32));
    let i = f.bin(BinOp::Rem, Ty::Usize, at, four);
    let e = f.element(s, i, four, 8);
    let v = f.load(Ty::U64, e, 0);
    let acc = f.bin(BinOp::Xor, Ty::U64, acc, v);
    f.store(Ty::U64, s, 40, acc);
    let at = f.load(Ty::Usize, s, 32);
    let at = f.bin(BinOp::Add, Ty::Usize, at, one);
    f.store(Ty::Usize, s, 32, at);
    f.jump(1, 1);
    let run = f.ret(None);
    let mut main = Fun::new(1, &[Ty::Usize], Ty::U64);
    let f = &mut main;
    let m = f.slot(48, 8);
    let m = f.at(m);
    for i in 0..6 { let ty = if i == 4 { Ty::Usize } else { Ty::U64 }; let v = f.c(ty, [3, 5, 9, 17, 1, 2][i]); f.store(ty, m, i as i32 * 8, v) }
    let n = f.arg(0);
    f.call(0, &[m, n], Ty::Unit);
    let (acc, at) = (f.load(Ty::U64, m, 40), f.load(Ty::Usize, m, 32));
    let at = f.i(Inst::Cast { from: Ty::Usize, to: Ty::U64, a: at });
    let v = f.bin(BinOp::Xor, Ty::U64, acc, at);
    let fns = [run, f.ret(Some(v))];
    check(&fns);
    for checks in [true, false] {
        let f = best(&fns[..1], checks);
        assert_eq!((count(&f, true, load), count(&f, true, store), count(&f, false, bounds)), (1, 0, 0), "{}", tovi_opt::print(&f));
    }
}

#[test]
fn indexes_that_go_down() {
    // fn f(p: &[u64], n: usize, i: usize) { p[i]; let mut j = i; while j > 0 { p[j]; j -= 1 } }
    let mut g = Fun::new(0, &[Ty::Usize, Ty::Usize, Ty::Usize], Ty::U64);
    let f = &mut g;
    let (j, sum) = (f.local(Ty::Usize), f.local(Ty::U64));
    let (p, n, i) = (f.arg(0), f.arg(1), f.arg(2));
    let e = f.element(p, i, n, 8);
    let v = f.load(Ty::U64, e, 0);
    f.set(j, i);
    f.set(sum, v);
    f.jump(0, 1);
    let (x, zero) = (f.get(j), f.u(0));
    let c = f.cmp(CmpOp::Gt, Ty::Usize, x, zero);
    f.branch(1, c, 2, 3);
    let (p, n, x, one, s) = (f.arg(0), f.arg(1), f.get(j), f.u(1), f.get(sum));
    let e = f.element(p, x, n, 8);
    let v = f.load(Ty::U64, e, 0);
    let s = f.bin(BinOp::Xor, Ty::U64, s, v);
    let x = f.bin(BinOp::Sub, Ty::Usize, x, one);
    f.set(j, x);
    f.set(sum, s);
    f.jump(1, 1);
    let s = f.get(sum);
    let g = f.ret(Some(s));
    let mut main = Fun::new(1, &[Ty::Usize], Ty::U64);
    let f = &mut main;
    let s = f.slot(64, 8);
    let (at, n, i) = (f.at(s), f.u(8), f.arg(0));
    for i in 0..8 { let x = f.c(Ty::U64, 1 << i); f.store(Ty::U64, at, i * 8, x) }
    let v = f.call(0, &[at, n, i], Ty::U64);
    let fns = [g, f.ret(Some(v))];
    check(&fns);
    for checks in [true, false] {
        let f = best(&fns[..1], checks);
        assert_eq!((count(&f, true, bounds), count(&f, false, bounds)), (0, 1), "{}", tovi_opt::print(&f));
    }
}

#[test]
fn indexes_that_go_both_ways() {
    // fn f(p: &[u64], n: usize, i: usize) { p[i]; let mut j = i; while j > 0 { p[j]; j = if j & 1 == 1 { j / 2 } else { j + 1 } } }
    let mut g = Fun::new(0, &[Ty::Usize, Ty::Usize, Ty::Usize], Ty::Usize);
    let f = &mut g;
    let j = f.local(Ty::Usize);
    let (p, n, i) = (f.arg(0), f.arg(1), f.arg(2));
    let e = f.element(p, i, n, 8);
    f.load(Ty::U64, e, 0);
    f.set(j, i);
    f.jump(0, 1);
    let (x, zero) = (f.get(j), f.u(0));
    let c = f.cmp(CmpOp::Gt, Ty::Usize, x, zero);
    f.branch(1, c, 2, 5);
    let (p, n, x, two, zero) = (f.arg(0), f.arg(1), f.get(j), f.u(2), f.u(0));
    let e = f.element(p, x, n, 8);
    let v = f.load(Ty::U64, e, 0);
    f.i(Inst::PrintVal { ty: Ty::U64, a: v });
    let r = f.bin(BinOp::Rem, Ty::Usize, x, two);
    let c = f.cmp(CmpOp::Ne, Ty::Usize, r, zero);
    f.branch(1, c, 3, 4);
    for op in [BinOp::Div, BinOp::Add] {
        let (x, k) = (f.get(j), f.u(if op == BinOp::Div { 2 } else { 1 }));
        let x = f.bin(op, Ty::Usize, x, k);
        f.set(j, x);
        f.jump(1, 1);
    }
    let x = f.get(j);
    let g = f.ret(Some(x));
    let mut main = Fun::new(1, &[Ty::Usize], Ty::Usize);
    let f = &mut main;
    let s = f.slot(56, 8);
    let (at, n, i) = (f.at(s), f.u(7), f.arg(0));
    for i in 0..7 { let x = f.c(Ty::U64, 1 << i); f.store(Ty::U64, at, i * 8, x) }
    let v = f.call(0, &[at, n, i], Ty::Usize);
    let fns = [g, f.ret(Some(v))];
    check(&fns);
    assert_eq!(count(&best(&fns[..1], true), true, bounds), 1);
}

#[test]
fn an_index_that_wraps() {
    // Element 2^64 / 24 + 1/3 begins at byte 8, in the next field of element 0.
    let mut g = Fun::new(0, &[Ty::Usize, Ty::Usize], Ty::U64);
    let f = &mut g;
    let (p, i, k, x) = (f.arg(0), f.arg(1), f.u(24), f.c(Ty::U64, 9));
    let old = f.load(Ty::U64, p, 8);
    let pos = Pos::default();
    let wrap = |f: &mut Fun, op, a, b| f.i(Inst::Bin { op, ty: Ty::Usize, a, b, trap: false, pos });
    let at = wrap(f, BinOp::Mul, i, k);
    let at = wrap(f, BinOp::Add, p, at);
    f.store(Ty::U64, at, 0, x);
    let new = f.load(Ty::U64, p, 8);
    let v = f.bin(BinOp::Xor, Ty::U64, old, new);
    let g = f.ret(Some(v));
    let mut main = Fun::new(1, &[], Ty::U64);
    let f = &mut main;
    let s = f.slot(24, 8);
    let (at, x, i) = (f.at(s), f.c(Ty::U64, 5), f.u((1u64 << 63) / 12 + 1));
    f.store(Ty::U64, at, 8, x);
    let v = f.call(0, &[at, i], Ty::U64);
    check(&[g, f.ret(Some(v))]);
}

/// A loop reads a place through an address made in the loop, then writes it
/// through one made before: what was there before the loop still counts.
#[test]
fn one_place_through_two_addresses() {
    let wrap = |f: &mut Fun, op, ty, a, b| f.i(Inst::Bin { op, ty, a, b, trap: false, pos: Pos::default() });
    let mut g = Fun::new(0, &[Ty::Usize, Ty::Usize], Ty::Unit);
    let f = &mut g;
    let i = f.local(Ty::Usize);
    let (p, eight, zero) = (f.arg(0), f.u(8), f.u(0));
    let before = wrap(f, BinOp::Add, Ty::Usize, p, eight);
    f.set(i, zero);
    f.jump(0, 1);
    let (p, eight, k) = (f.arg(0), f.u(8), f.c(Ty::U64, 3));
    let at = wrap(f, BinOp::Add, Ty::Usize, p, eight);
    let x = f.load(Ty::U64, at, 0);
    let x = wrap(f, BinOp::Mul, Ty::U64, x, k);
    f.store(Ty::U64, before, 0, x);
    let (x, one, n) = (f.get(i), f.u(1), f.arg(1));
    let x = f.bin(BinOp::Add, Ty::Usize, x, one);
    f.set(i, x);
    let c = f.cmp(CmpOp::Lt, Ty::Usize, x, n);
    f.branch(1, c, 1, 2);
    let g = f.ret(None);
    let mut main = Fun::new(1, &[Ty::Usize, Ty::U64], Ty::U64);
    let f = &mut main;
    let s = f.slot(16, 8);
    let (at, n, x) = (f.at(s), f.arg(0), f.arg(1));
    f.store(Ty::U64, at, 8, x);
    f.call(0, &[at, n], Ty::Unit);
    let v = f.load(Ty::U64, at, 8);
    let fns = [g, f.ret(Some(v))];
    check(&fns);
    // As it is written, with nothing that makes one address of the two.
    let o = Options { passes: pass::CARRY | pass::PROMOTE, ..Options::default() };
    compare(&fns, SymId(1), &[vec![1, 5], vec![4, 7]], o, 20_000).unwrap();
}

#[test]
fn reads_stay_behind_their_tests() {
    // fn f(p: &[u64], n: usize, i: usize) -> u64 { if i < n { p[i] } else { 7 } }
    let mut g = Fun::new(0, &[Ty::Usize, Ty::Usize, Ty::Usize], Ty::U64);
    let f = &mut g;
    let (n, i) = (f.arg(1), f.arg(2));
    let c = f.cmp(CmpOp::Lt, Ty::Usize, i, n);
    f.branch(0, c, 1, 2);
    let (p, n, i) = (f.arg(0), f.arg(1), f.arg(2));
    let e = f.element(p, i, n, 8);
    let v = f.load(Ty::U64, e, 0);
    f.ret(Some(v));
    let seven = f.c(Ty::U64, 7);
    let g = f.ret(Some(seven));
    let mut main = Fun::new(1, &[Ty::Usize], Ty::U64);
    let f = &mut main;
    let s = f.slot(8, 8);
    let (at, n, i, x) = (f.at(s), f.u(1), f.arg(0), f.c(Ty::U64, 5));
    f.store(Ty::U64, at, 0, x);
    let v = f.call(0, &[at, n, i], Ty::U64);
    let fns = [g, f.ret(Some(v))];
    check(&fns);
    assert_eq!(count(&best(&fns[..1], true), false, bounds), 0);
}

#[test]
fn fields_of_two_elements() {
    // struct B { x: f64, y: f64, m: f64 }   (24 bytes, and 32 with one more field)
    // fn f(b: &mut [B; 4], i: usize) { let i = i % 4; for j in 0..4 { b[j].y += b[i].x * b[i].m; } }
    for stride in [24, 32] {
        let mut g = Fun::new(0, &[Ty::Usize, Ty::Usize], Ty::Unit);
        let f = &mut g;
        let j = f.local(Ty::Usize);
        let (i, zero, four) = (f.arg(1), f.u(0), f.u(4));
        let i = f.bin(BinOp::Rem, Ty::Usize, i, four);
        f.set(Local(1), i);
        f.set(j, zero);
        f.jump(0, 1);
        f.head(j, |f| f.u(4), 2, 3);
        let (b, i, x, four) = (f.arg(0), f.arg(1), f.get(j), f.u(4));
        let (p, q) = (f.element(b, i, four, stride), f.element(b, x, four, stride));
        let (x, m, y) = (f.load(Ty::F64, p, 0), f.load(Ty::F64, p, 16), f.load(Ty::F64, q, 8));
        let v = f.bin(BinOp::Mul, Ty::F64, x, m);
        let v = f.bin(BinOp::Add, Ty::F64, y, v);
        f.store(Ty::F64, q, 8, v);
        f.next(j, 1);
        let g = f.ret(None);
        let mut main = Fun::new(1, &[Ty::Usize], Ty::F64);
        let f = &mut main;
        let s = f.slot(stride as u32 * 4, 8);
        let at = f.at(s);
        for i in 0..stride as i32 / 2 { let x = f.d(i as f64 + 0.5); f.store(Ty::F64, at, i * 8, x) }
        let i = f.arg(0);
        f.call(0, &[at, i], Ty::Unit);
        let v = f.load(Ty::F64, at, stride as i32 + 8);
        let fns = [g, f.ret(Some(v))];
        check(&fns);
        let f = best(&fns[..1], true);
        assert_eq!((count(&f, true, load), count(&f, true, store), count(&f, false, bounds)), (1, 1, 0), "{}", tovi_opt::print(&f));
    }
}

#[test]
fn one_loop_after_another() {
    // fn f(p: &mut u64, a: u64) { loop { *p += 1; if *p & 7 == a & 7 { break } } loop { *p += 3; if *p & 7 == a & 7 { break } } }
    let mut g = Fun::new(0, &[Ty::Usize, Ty::U64], Ty::Unit);
    let f = &mut g;
    f.jump(0, 1);
    for (b, by) in [(1, 1), (2, 3)] {
        let p = f.arg(0);
        let (x, k, seven) = (f.load(Ty::U64, p, 0), f.c(Ty::U64, by), f.c(Ty::U64, 7));
        let x = f.bin(BinOp::Add, Ty::U64, x, k);
        f.store(Ty::U64, p, 0, x);
        let a = f.arg(1);
        let pos = Pos::default();
        let and = |f: &mut Fun, a| f.i(Inst::Bin { op: BinOp::And, ty: Ty::U64, a, b: seven, trap: false, pos });
        let (x, a) = (and(f, x), and(f, a));
        let c = f.cmp(CmpOp::Ne, Ty::U64, x, a);
        f.branch(1, c, b, b + 1);
    }
    let g = f.ret(None);
    let mut main = Fun::new(1, &[Ty::U64], Ty::U64);
    let f = &mut main;
    let s = f.slot(8, 8);
    let (at, zero, a) = (f.at(s), f.c(Ty::U64, 0), f.arg(0));
    f.store(Ty::U64, at, 0, zero);
    f.call(0, &[at, a], Ty::Unit);
    let v = f.load(Ty::U64, at, 0);
    let fns = [g, f.ret(Some(v))];
    check(&fns);
    let f = best(&fns[..1], true);
    assert_eq!(count(&f, true, memory), 0, "{}", tovi_opt::print(&f));
}

#[test]
fn recursion_that_keeps_an_address() {
    // fn f(n: u64, p: &u64) -> u64 { let s = n; if n == 0 { *p } else { f(n - 1, &s) } }
    let mut g = Fun::new(0, &[Ty::U64, Ty::Usize], Ty::U64);
    let f = &mut g;
    let s = f.slot(8, 8);
    let (at, n, zero) = (f.at(s), f.arg(0), f.c(Ty::U64, 0));
    f.store(Ty::U64, at, 0, n);
    let c = f.cmp(CmpOp::Eq, Ty::U64, n, zero);
    f.branch(0, c, 1, 2);
    let p = f.arg(1);
    let v = f.load(Ty::U64, p, 0);
    f.ret(Some(v));
    let (at, n, one) = (f.at(s), f.arg(0), f.c(Ty::U64, 1));
    let n = f.bin(BinOp::Sub, Ty::U64, n, one);
    let v = f.call(0, &[n, at], Ty::U64);
    let g = f.ret(Some(v));
    let mut main = Fun::new(1, &[Ty::U64], Ty::U64);
    let f = &mut main;
    let s = f.slot(8, 8);
    let (at, k, n) = (f.at(s), f.c(Ty::U64, 99), f.arg(0));
    f.store(Ty::U64, at, 0, k);
    let pos = Pos::default();
    let n = f.i(Inst::Bin { op: BinOp::And, ty: Ty::U64, a: n, b: k, trap: false, pos });
    let v = f.call(0, &[n, at], Ty::U64);
    check(&[g, f.ret(Some(v))]);
}

#[test]
fn reads_leave_loops_and_covered_writes_go() {
    // fn f(p: &u64, q: &mut u64, n: usize) -> u64 { let mut s = 0; for _ in 0..n { s ^= *p } *q = 1; *q = s; *q }
    let mut g = Fun::new(0, &[Ty::Usize, Ty::Usize, Ty::Usize], Ty::U64);
    let f = &mut g;
    let (s, i) = (f.local(Ty::U64), f.local(Ty::Usize));
    let (zero, one) = (f.u(0), f.c(Ty::U64, 1));
    f.set(i, zero);
    f.set(s, one);
    f.jump(0, 1);
    f.head(i, |f| f.arg(2), 2, 3);
    let (p, x) = (f.arg(0), f.get(s));
    let v = f.load(Ty::U64, p, 0);
    let x = f.bin(BinOp::Xor, Ty::U64, x, v);
    f.set(s, x);
    f.next(i, 1);
    let (q, one, x) = (f.arg(1), f.c(Ty::U64, 1), f.get(s));
    f.store(Ty::U64, q, 0, one);
    f.store(Ty::U64, q, 0, x);
    let v = f.load(Ty::U64, q, 0);
    let g = f.ret(Some(v));
    let f = best(&[g.clone()], true);
    assert_eq!((count(&f, true, memory), count(&f, false, load), count(&f, false, store)), (0, 1, 1), "{}", tovi_opt::print(&f));
    // p and q are the same here.
    let mut main = Fun::new(1, &[Ty::Usize], Ty::U64);
    let f = &mut main;
    let a = f.slot(8, 8);
    let (a, five, n) = (f.at(a), f.c(Ty::U64, 5), f.arg(0));
    f.store(Ty::U64, a, 0, five);
    let v = f.call(0, &[a, a, n], Ty::U64);
    check(&[g, f.ret(Some(v))]);
}

#[test]
fn copies_of_copies() {
    // let mut a: [u64; 4]; for i in 0..4 { a[i] = i } let b = a; let m = b; let c = m; c[k % 4] ^ d
    // Nothing looks into b and m, no element is used by its number, and d becomes a value.
    let mut f = Fun::new(0, &[Ty::Usize, Ty::Usize], Ty::Usize);
    let (a, b, m, c, d) = (f.slot(32, 8), f.slot(32, 8), f.slot(32, 8), f.slot(32, 8), f.slot(8, 8));
    let i = f.local(Ty::Usize);
    let (at, x, zero) = (f.at(d), f.arg(0), f.u(0));
    f.store(Ty::Usize, at, 0, x);
    f.set(i, zero);
    f.jump(0, 1);
    f.head(i, |f| f.u(4), 2, 3);
    let (at, x, four) = (f.at(a), f.get(i), f.u(4));
    let e = f.element(at, x, four, 8);
    f.store(Ty::Usize, e, 0, x);
    f.next(i, 1);
    let (from, to, next, end, d) = (f.at(a), f.at(b), f.at(m), f.at(c), f.at(d));
    f.copy(to, from, 32);
    f.copy(next, to, 32);
    f.copy(end, next, 32);
    let (k, four) = (f.arg(1), f.u(4));
    let k = f.bin(BinOp::Rem, Ty::Usize, k, four);
    let e = f.element(end, k, four, 8);
    let (x, y) = (f.load(Ty::Usize, e, 0), f.load(Ty::Usize, d, 0));
    let v = f.bin(BinOp::Xor, Ty::Usize, x, y);
    check(&[f.ret(Some(v))]);
}

#[test]
fn parts_of_values() {
    // Four bytes of eight are changed and read, in a slot that could go otherwise.
    let mut f = Fun::new(0, &[Ty::U64, Ty::U32, Ty::Bool], Ty::U64);
    let s = f.slot(16, 8);
    let (at, x, y) = (f.at(s), f.arg(0), f.arg(1));
    f.store(Ty::U64, at, 0, x);
    f.store(Ty::U64, at, 8, x);
    let c = f.arg(2);
    f.branch(0, c, 1, 2);
    let at = f.at(s);
    f.store(Ty::U32, at, 4, y);
    f.store(Ty::I64, at, 8, x);
    f.jump(0, 2);
    let at = f.at(s);
    let (a, b, c) = (f.load(Ty::U64, at, 0), f.load(Ty::U16, at, 6), f.load(Ty::U64, at, 8));
    let b = f.i(Inst::Cast { from: Ty::U16, to: Ty::U64, a: b });
    let v = f.bin(BinOp::Xor, Ty::U64, a, b);
    let v = f.bin(BinOp::Xor, Ty::U64, v, c);
    check(&[f.ret(Some(v))]);
}

#[test]
fn checks_of_indexes() {
    // What must hold of i, given n, for a[i] to need no check.
    let one = |how: usize| {
        let mut g = Fun::new(0, &[Ty::Usize, Ty::Usize, Ty::Usize], Ty::Usize);
        let f = &mut g;
        let (x, j, n, k) = (f.arg(0), f.arg(1), f.arg(2), f.u(1));
        // As in a build without overflow checks.
        let wrap = |f: &mut Fun, op, a, b| f.i(Inst::Bin { op, ty: Ty::Usize, a, b, trap: false, pos: Pos::default() });
        let c = match how {
            8 => { let m = wrap(f, BinOp::Sub, n, k); f.cmp(CmpOp::Lt, Ty::Usize, x, m) }
            0 | 4 | 7 => f.cmp(CmpOp::Lt, Ty::Usize, x, n),
            1 => { let m = f.bin(BinOp::Sub, Ty::Usize, n, k); f.cmp(CmpOp::Lt, Ty::Usize, x, m) }
            2 => { let a = f.cmp(CmpOp::Lt, Ty::Usize, x, j); let b = f.cmp(CmpOp::Le, Ty::Usize, j, n); f.i(Inst::Bin { op: BinOp::And, ty: Ty::Bool, a, b, trap: false, pos: Pos::default() }) }
            3 => f.cmp(CmpOp::Ne, Ty::Usize, n, k),
            _ => f.cmp(CmpOp::Le, Ty::Usize, x, n),
        };
        f.branch(0, c, 1, 2);
        let (x, j, n, k) = (f.arg(0), f.arg(1), f.arg(2), f.u(1));
        let i = match how {
            1 | 5 => f.bin(BinOp::Add, Ty::Usize, x, k),
            3 => f.bin(BinOp::Rem, Ty::Usize, x, n),
            4 => { let m = f.bin(BinOp::Sub, Ty::Usize, n, k); let r = f.bin(BinOp::Rem, Ty::Usize, j, n); f.bin(BinOp::Sub, Ty::Usize, m, r) }
            7 => { let (a, b) = (f.bin(BinOp::Rem, Ty::Usize, j, n), f.bin(BinOp::Rem, Ty::Usize, x, n)); wrap(f, BinOp::Sub, a, b) }
            8 => wrap(f, BinOp::Add, x, k),
            _ => x,
        };
        let pos = f.pos();
        f.i(Inst::Bounds { index: i, len: n, pos });
        f.jump(0, 2);
        let x = f.arg(0);
        f.ret(Some(x))
    };
    for (how, left) in [(0, 0), (1, 0), (2, 0), (3, 0), (4, 0), (5, 1), (6, 1), (7, 1), (8, 1)] {
        let f = one(how);
        check(std::slice::from_ref(&f));
        let f = best(&[f], true);
        assert_eq!(count(&f, false, bounds), left, "{how}: {}", tovi_opt::print(&f));
    }
}

#[test]
fn frames_stay_small() {
    let big = |size: u32| {
        let mut f = Fun::new(0, &[Ty::Usize], Ty::U8);
        let s = f.slot(size, 8);
        let (at, zero, n) = (f.at(s), f.c(Ty::I32, 0), f.u(size as u64));
        f.i(Inst::CallC { f: CFn::Memset, args: vec![at, zero, n] });
        let (i, n) = (f.arg(0), f.u(size as u64));
        let e = f.element(at, i, n, 1);
        let v = f.load(Ty::U8, e, 0);
        f.ret(Some(v))
    };
    let frame = |fns: &[IrFn]| best(fns, true).slots.iter().map(|s| s.size).sum::<u32>();
    let user = |calls: usize, itself: bool| {
        let mut f = Fun::new(1, &[Ty::Usize], Ty::U8);
        let n = f.arg(0);
        let mut v = f.c(Ty::U8, 0);
        for _ in 0..calls { v = f.call(0, &[n], Ty::U8) }
        if itself {
            let seven = f.u(7);
            let c = f.cmp(CmpOp::Lt, Ty::Usize, n, seven);
            f.branch(0, c, 1, 2);
            let (n, one) = (f.arg(0), f.u(1));
            let n = f.bin(BinOp::Add, Ty::Usize, n, one);
            let v = f.call(1, &[n], Ty::U8);
            f.i(Inst::PrintVal { ty: Ty::U8, a: v });
            f.ret(Some(v));
            let nine = f.c(Ty::U8, 9);
            return f.ret(Some(nine));
        }
        f.ret(Some(v))
    };
    for (size, calls, itself, want) in [(400, 1, false, 400), (40_000, 1, false, 0), (400, 1, true, 0), (32, 1, true, 32)] {
        let fns = [big(size), user(calls, itself)];
        check(&fns);
        assert_eq!(frame(&fns), want, "{size} {itself}");
    }
    assert!(frame(&[big(400), user(100, false)]) <= 4096);
}

/// Give an address back: after calling itself, so that it stays a call, or at once.
fn gives_back(sym: u32, deep: bool) -> IrFn {
    // fn f(p: &mut [u64; 2], n: usize) -> &mut u64 { if n > 0 { let q = f(p, n - 1); *q += 1; q } else { &mut p[1] } }
    let mut f = Fun::new(sym, &[Ty::Usize, Ty::Usize], Ty::Usize);
    if deep {
        let (n, zero) = (f.arg(1), f.u(0));
        let more = f.cmp(CmpOp::Ne, Ty::Usize, n, zero);
        f.branch(0, more, 1, 2);
        let (p, n, one) = (f.arg(0), f.arg(1), f.u(1));
        let n = f.bin(BinOp::Sub, Ty::Usize, n, one);
        let q = f.call(sym, &[p, n], Ty::Usize);
        let (v, one) = (f.load(Ty::U64, q, 0), f.c(Ty::U64, 1));
        let v = f.i(Inst::Bin { op: BinOp::Add, ty: Ty::U64, a: v, b: one, trap: false, pos: Pos::default() });
        f.store(Ty::U64, q, 0, v);
        f.ret(Some(q));
    }
    let (p, by) = (f.arg(0), f.u(8));
    let q = f.bin(BinOp::Add, Ty::Usize, p, by);
    f.ret(Some(q))
}

#[test]
fn addresses_that_travel() {
    // Random blocks in a loop that keep addresses of three slots in variables, copy them,
    // get them back from calls, and read and write through them and directly. With odd
    // seeds, addresses other than that of the first slot come from calls only.
    for seed in 0..400 {
        let mut r = Rng(seed);
        let mut g = Fun::new(2, &[Ty::Usize, Ty::U64], Ty::U64);
        let f = &mut g;
        let slots = [f.slot(16, 8), f.slot(16, 8), f.slot(16, 8)];
        let (refs, turns, sum) = ([f.local(Ty::Usize), f.local(Ty::Usize)], f.local(Ty::Usize), f.local(Ty::U64));
        for (i, s) in slots.into_iter().enumerate() {
            let (at, v) = (f.at(s), f.c(Ty::U64, 10 * i as u64));
            f.store(Ty::U64, at, 0, v);
            f.store(Ty::U64, at, 8, v);
        }
        for (l, s) in refs.into_iter().zip(slots) { let at = f.at(if seed % 2 == 0 { s } else { slots[0] }); f.set(l, at) }
        let count = 2 + r.below(5) as u32;
        f.jump(0, 1);
        for b in 0..count {
            for _ in 0..1 + r.below(4) {
                let l = r.pick(&refs);
                // An address with room for 8 bytes behind it, or for 16.
                let at = if r.one_in(2) { f.get(l) } else { let s = r.pick(&slots); f.at(s) };
                match r.below(7) {
                    0 if seed % 2 == 0 => f.set(l, at),
                    0 => {}
                    1 => { let s = r.pick(&slots); let (at, n) = (f.at(s), f.u(r.below(3) as u64)); let q = f.call(r.below(2) as u32, &[at, n], Ty::Usize); f.set(l, q) }
                    2 | 3 => { let (v, s) = (f.load(Ty::U64, at, 0), f.get(sum)); let v = f.i(Inst::Bin { op: BinOp::Xor, ty: Ty::U64, a: v, b: s, trap: false, pos: Pos::default() }); f.set(sum, v) }
                    4 | 5 => { let v = if r.one_in(2) { f.get(sum) } else { f.c(Ty::U64, r.below(100) as u64) }; f.store(Ty::U64, at, 0, v) }
                    _ => { let s = r.pick(&slots); let to = f.at(s); f.copy(to, at, 8) }
                }
            }
            if b + 1 == count { break }
            if r.one_in(3) { f.jump(1, 2 + b); continue }
            let (n, bit) = (f.get(turns), f.u(1 << r.below(3)));
            let n = f.i(Inst::Bin { op: BinOp::And, ty: Ty::Usize, a: n, b: bit, trap: false, pos: Pos::default() });
            let zero = f.u(0);
            let c = f.cmp(CmpOp::Eq, Ty::Usize, n, zero);
            f.branch(1, c, 2 + b, 2 + b + r.below((count - 1 - b) as usize) as u32);
        }
        let (n, one, most) = (f.get(turns), f.u(1), f.u(7));
        let n = f.bin(BinOp::Add, Ty::Usize, n, one);
        f.set(turns, n);
        let c = f.cmp(CmpOp::Lt, Ty::Usize, n, most);
        f.branch(1, c, 1, count + 1);
        for s in slots { let at = f.at(s); for off in [0, 8] { let v = f.load(Ty::U64, at, off); f.i(Inst::PrintVal { ty: Ty::U64, a: v }); } }
        let v = f.get(sum);
        let last = f.ret(Some(v));
        let fns = [gives_back(0, true), gives_back(1, false), last];
        for passes in pass::ALL.iter().flat_map(|p| [p.0, !p.0]).chain([u32::MAX, pass::INLINE | pass::PROMOTE, pass::SIMPLIFY | pass::MEMORY]) {
            if let Err(e) = compare(&fns, SymId(2), &[vec![0, 0]], Options { overflow_checks: true, passes }, 20_000) { panic!("seed {seed} passes {passes:#x}: {e}") }
        }
    }
}

#[test]
fn an_address_from_a_call() {
    // let mut s = [1, 1]; let q = give(&mut s, n); let a = s[1]; *q = 7; print(s[1]); a
    for deep in [true, false] {
        let mut g = Fun::new(1, &[Ty::Usize], Ty::U64);
        let f = &mut g;
        let s = f.slot(16, 8);
        let (at, one, seven, n, three) = (f.at(s), f.c(Ty::U64, 1), f.c(Ty::U64, 7), f.arg(0), f.u(3));
        f.store(Ty::U64, at, 0, one);
        f.store(Ty::U64, at, 8, one);
        let n = f.i(Inst::Bin { op: BinOp::And, ty: Ty::Usize, a: n, b: three, trap: false, pos: Pos::default() });
        let q = f.call(0, &[at, n], Ty::Usize);
        let a = f.load(Ty::U64, at, 8);
        f.store(Ty::U64, q, 0, seven);
        let b = f.load(Ty::U64, at, 8);
        f.i(Inst::PrintVal { ty: Ty::U64, a: b });
        check(&[gives_back(0, deep), f.ret(Some(a))]);
    }
}

/// Text is read and written in parts of 1, 2, 4 and 8 bytes at any address, and the parts
/// may overlap: random ones, some at places that are not known, before, in and after a loop.
#[test]
fn text_in_parts_of_any_size() {
    const SIZES: [Ty; 4] = [Ty::U8, Ty::U16, Ty::U32, Ty::U64];
    let mut r = Rng(11);
    for _ in 0..400 {
        let mut f = Fun::new(0, &[Ty::Usize, Ty::U64], Ty::U64);
        let (s, i, sum) = (f.slot(32, 8), f.local(Ty::Usize), f.local(Ty::U64));
        let base = f.at(s);
        for k in 0..4 { let v = f.c(Ty::U64, r.next()); f.store(Ty::U64, base, k * 8, v) }
        let mut some = |f: &mut Fun, most: usize| for _ in 0..1 + r.below(most) {
            let (ty, off, base) = (r.pick(&SIZES), [r.below(4), r.below(13)][r.below(2)] as i32, f.at(s));
            let at = match r.below(3) {
                0 => base,
                n => {
                    let (x, m) = (f.get([Local(0), i][n - 1]), f.u(12));
                    let x = f.bin(BinOp::Rem, Ty::Usize, x, m);
                    f.bin(BinOp::Add, Ty::Usize, base, x)
                }
            };
            if r.one_in(2) {
                let v = if r.one_in(3) { f.c(Ty::U64, r.next()) } else { let l = r.pick(&[Local(1), sum]); f.get(l) };
                let v = if ty == Ty::U64 { v } else { f.i(Inst::Cast { from: Ty::U64, to: ty, a: v }) };
                f.store(ty, at, off, v);
            } else {
                let v = f.load(ty, at, off);
                let v = if ty == Ty::U64 { v } else { f.i(Inst::Cast { from: ty, to: Ty::U64, a: v }) };
                let (old, k, pos) = (f.get(sum), f.c(Ty::U64, 31), f.pos());
                let old = f.i(Inst::Bin { op: BinOp::Mul, ty: Ty::U64, a: old, b: k, trap: false, pos });
                let v = f.bin(BinOp::Xor, Ty::U64, old, v);
                f.set(sum, v);
            }
        };
        some(&mut f, 8);
        f.jump(0, 1);
        f.head(i, |f| f.u(3), 2, 3);
        some(&mut f, 8);
        f.next(i, 1);
        some(&mut f, 8);
        let v = f.get(sum);
        let f = f.ret(Some(v));
        let args: Vec<Vec<u64>> = (0..5).map(|n| vec![n * 5 + r.below(3) as u64, r.next()]).collect();
        for passes in [u32::MAX, 0, pass::SIMPLIFY | pass::MEMORY, !pass::MEMORY] {
            if let Err(e) = compare(&[f.clone()], f.sym, &args, Options { overflow_checks: false, passes }, 20_000) { panic!("passes {passes:#x}: {e}") }
        }
    }
}

#[test]
fn constant_table_loads() {
    for i in [0, 1, 2, 3, 4, u64::MAX] {
        let mut b = Fun::new(0, &[], Ty::U16);
        b.f.tables.push(Table { bytes: (1..=8).collect(), ..Table::default() }.into());
        let base = b.i(Inst::TableAddr(0));
        let (index, len) = (b.u(i), b.u(4));
        let addr = b.element(base, index, len, 2);
        let x = b.load(Ty::U16, addr, 0);
        let fns = [b.ret(Some(x))];
        check(&fns);
        if i < 4 { assert_eq!(count(&best(&fns, false), false, load), 0); }
    }
    for (links, funcs) in [(vec![0], vec![]), (vec![], vec![(0, SymId(0))])] {
        let mut b = Fun::new(0, &[], Ty::Usize);
        b.f.tables.push(Table { writable: vec![], bytes: vec![0; 8], links, funcs }.into());
        let addr = b.i(Inst::TableAddr(0));
        let x = b.load(Ty::Usize, addr, 0);
        assert_eq!(count(&best(&[b.ret(Some(x))], false), false, load), 1);
    }
}

#[test]
fn mutual_recursion_limits_the_whole_frame_before_inlining() {
    let mut helper = Fun::new(0, &[Ty::Usize], Ty::U8);
    let slot = helper.slot(48, 8);
    let p = helper.at(slot);
    let zero = helper.c(Ty::I32, 0);
    let i = helper.arg(0);
    let len = helper.u(48);
    helper.i(Inst::CallC { f: CFn::Memset, args: vec![p, zero, len] });
    let addr = helper.element(p, i, len, 1);
    let v = helper.load(Ty::U8, addr, 0);
    let helper = helper.ret(Some(v));
    let mut a = Fun::new(1, &[Ty::Usize], Ty::U8);
    let n = a.arg(0);
    for _ in 0..4 {
        let v = a.call(0, &[n], Ty::U8);
        a.i(Inst::PrintVal { ty: Ty::U8, a: v });
    }
    let r = a.call(2, &[n], Ty::U8);
    let a = a.ret(Some(r));
    let mut b = Fun::new(2, &[Ty::Usize], Ty::U8);
    let n = b.arg(0);
    let r = b.call(1, &[n], Ty::U8);
    let fns = [helper, b.ret(Some(r)), a];
    let f = best(&fns, false);
    assert_eq!(f.slots.iter().map(|s| s.size).sum::<u32>(), 48);
}

#[test]
fn atomics_are_observable_and_invalidate_shared_loads() {
    use AtomicOp::*;
    for op in [Load, Store, Swap, CompareExchange, Add, Sub, And, Or, Xor, Nand, Min, Max, Fence, CompilerFence] {
        let mut b = Fun::new(0, &[Ty::Usize, Ty::Usize], Ty::Usize);
        let (shared, addr, x, order) = (b.arg(0), b.arg(1), b.u(5), b.c(Ty::U8, 4));
        let a = b.load(Ty::Usize, shared, 0);
        let ty = if op.inputs() == 0 { Ty::Unit } else { Ty::Usize };
        let mut args = [addr, x, x][..op.inputs()].to_vec();
        args.push(order);
        if op == CompareExchange { args.push(order) }
        for _ in 0..2 { b.i(Inst::Atomic { op, ty, args: args.clone() }); }
        let z = b.load(Ty::Usize, shared, 0);
        let v = b.bin(BinOp::Xor, Ty::Usize, a, z);
        let f = best(&[b.ret(Some(v))], false);
        let events: Vec<_> = f.blocks.iter().flat_map(|b| &b.nodes).filter_map(|&v| match f.node(v).op {
            Op::Load { .. } => Some(None),
            Op::Atomic { op, .. } => Some(Some(op)),
            _ => None,
        }).collect();
        assert_eq!(events, [None, Some(op), Some(op), None]);
    }
}

#[test]
fn atomic_updates_through_each_pass() {
    use AtomicOp::*;
    for ty in [Ty::I8, Ty::U8, Ty::I16, Ty::U16, Ty::I32, Ty::U32, Ty::I64, Ty::U64, Ty::Usize] {
        let mut b = Fun::new(0, &[ty, ty], ty);
        let slot = b.slot(8, 8);
        let (addr, a, x, order) = (b.at(slot), b.arg(0), b.arg(1), b.c(Ty::U8, 4));
        b.store(ty, addr, 0, a);
        for op in [Min, Max, Nand, Add, Sub, Xor] { b.i(Inst::Atomic { op, ty, args: vec![addr, x, order] }); }
        b.i(Inst::Atomic { op: CompareExchange, ty, args: vec![addr, a, x, order, order] });
        let v = b.i(Inst::Atomic { op: Load, ty, args: vec![addr, order] });
        check(&[b.ret(Some(v))]);
    }
}

#[test]
fn atomic_and_shared_load_stay_in_loop() {
    let mut b = Fun::new(0, &[Ty::Usize, Ty::Usize, Ty::Usize], Ty::Usize);
    let (i, sum, zero) = (b.local(Ty::Usize), b.local(Ty::Usize), b.u(0));
    b.set(i, zero);
    b.set(sum, zero);
    b.jump(0, 1);
    b.head(i, |b| b.arg(2), 2, 3);
    let (p, q, order) = (b.arg(0), b.arg(1), b.c(Ty::U8, 1));
    b.i(Inst::Atomic { op: AtomicOp::Load, ty: Ty::Usize, args: vec![p, order] });
    let (x, y) = (b.get(sum), b.load(Ty::Usize, q, 0));
    let z = b.bin(BinOp::Xor, Ty::Usize, x, y);
    b.set(sum, z);
    b.next(i, 1);
    let result = b.get(sum);
    let mut f = best(&[b.ret(Some(result))], false);
    assert_eq!(count(&f, true, load), 1);
    assert_eq!(count(&f, true, |o| matches!(o, Op::Atomic { .. })), 1);
    for node in &mut f.nodes {
        if let Op::Atomic { args, .. } = &mut node.op { args.len -= 1; }
    }
    assert!(tovi_ssa::verify::verify(&f).is_err());
}

/// Two variants have an address and a number at one place: with `mixes`, a load depends on the last store of either.
#[test]
fn mixed_places_keep_their_order() {
    for ty in [Ty::U64, Ty::I64, Ty::F64] {
        let mut f = Fun::new(0, &[ty, Ty::Usize], Ty::U64);
        f.f.mixes = true;
        let s = f.slot(8, 8);
        let (at, x, n) = (f.i(Inst::SlotAddr(s)), f.i(Inst::Get(Local(0))), f.i(Inst::Get(Local(1))));
        f.i(Inst::Store { ty: Ty::Usize, addr: at, off: 0, a: n });
        f.i(Inst::Store { ty, addr: at, off: 0, a: x });
        let v = f.i(Inst::Load { ty: Ty::Usize, addr: at, off: 0 });
        let v = f.i(Inst::Cast { from: Ty::Usize, to: Ty::U64, a: v });
        let f = f.ret(Some(v));
        check(&[f]);
    }
}

/// Two slots of an enum whose variants have a length and smaller numbers at one place, copied to and fro: random ones.
/// Whatever is written is found, and nothing stays in memory.
#[test]
fn lengths_and_numbers_in_one_cell() {
    const TYPES: [Ty; 10] = [Ty::F32, Ty::F64, Ty::Bool, Ty::U8, Ty::U16, Ty::I32, Ty::U32, Ty::I64, Ty::U64, Ty::Usize];
    let mut r = Rng(12);
    for seed in 0..300 {
        let mut f = Fun::new(0, &[Ty::Usize, Ty::U64], Ty::U64);
        f.f.mixes = true;
        let (slots, i, sum) = ([f.slot(16, 8), f.slot(16, 8)], f.local(Ty::Usize), f.local(Ty::U64));
        // Every number begins where the word does, or some are the upper half of it.
        let halves = seed % 2 == 1;
        for s in slots { for k in 0..2 { let (at, v) = (f.at(s), f.u(r.next() >> 1)); f.store(Ty::Usize, at, k * 8, v) } }
        let bit = |f: &mut Fun, v| { let (k, one) = (f.c(Ty::U64, 3), f.c(Ty::U64, 1)); let v = f.bin(BinOp::And, Ty::U64, v, k); f.cmp(CmpOp::Eq, Ty::U64, v, one) };
        let mut some = |f: &mut Fun, most: usize| for _ in 0..1 + r.below(most) {
            let (ty, s) = (r.pick(&TYPES), r.below(2));
            let (at, off) = (f.at(slots[s]), r.below(2) as i32 * 8);
            let off = off + if halves && ty.size() == 4 && r.one_in(2) { 4 } else { 0 };
            match r.below(3) {
                0 => { let from = f.at(slots[1 - s]); f.copy(at, from, 16) }
                1 => {
                    let v = if r.one_in(3) { f.c(Ty::U64, r.next()) } else { let l = r.pick(&[Local(1), sum]); f.get(l) };
                    let v = if ty == Ty::Bool { bit(f, v) } else if ty.is_float() { let v = bit(f, v); let v = f.i(Inst::Cast { from: Ty::Bool, to: Ty::I32, a: v }); f.i(Inst::Cast { from: Ty::I32, to: ty, a: v }) } else if ty == Ty::U64 { v } else { f.i(Inst::Cast { from: Ty::U64, to: ty, a: v }) };
                    f.store(ty, at, off, v);
                }
                _ => {
                    // Only what was written as a bool is one.
                    if ty == Ty::Bool { let v = f.get(Local(1)); let v = bit(f, v); f.store(ty, at, off, v) }
                    // The bits of a decimal are looked at as a comparison and as a number: also of what is none.
                    let v = f.load(ty, at, off);
                    let v = if ty == Ty::U64 { v } else { f.i(Inst::Cast { from: ty, to: Ty::U64, a: v }) };
                    let (old, k, pos) = (f.get(sum), f.c(Ty::U64, 31), f.pos());
                    let old = f.i(Inst::Bin { op: BinOp::Mul, ty: Ty::U64, a: old, b: k, trap: false, pos });
                    let v = f.bin(BinOp::Xor, Ty::U64, old, v);
                    f.set(sum, v);
                }
            }
        };
        some(&mut f, 8);
        f.jump(0, 1);
        f.head(i, |f| f.u(3), 2, 3);
        some(&mut f, 8);
        f.next(i, 1);
        some(&mut f, 8);
        let v = f.get(sum);
        let f = f.ret(Some(v));
        let args: Vec<Vec<u64>> = (0..4).map(|n| vec![n, r.next()]).collect();
        for passes in [u32::MAX, 0, pass::PROMOTE, !pass::PROMOTE, pass::SIMPLIFY | pass::MEMORY] {
            if let Err(e) = compare(&[f.clone()], f.sym, &args, Options { overflow_checks: false, passes }, 20_000) { panic!("seed {seed} passes {passes:#x}: {e}") }
        }
        assert_eq!(count(&best(&[f], false), false, memory), 0, "seed {seed}");
    }
}

/// A bool that is a byte too and lies where another variant has a length, in a slot. That is copied to memory, where there was a
/// bool before, and the bool is read there. Whichever the slot had first, `promote` tells the others that they share bytes.
#[test]
fn a_bool_beside_a_byte_and_a_length() {
    let mut bad = vec![];
    for (order, turn, mixes) in (0..48).map(|n| (n % 6, n / 6 % 4, n >= 24)) {
        let mut f = Fun::new(1, &[Ty::Usize, Ty::Bool, Ty::Usize, Ty::Bool], Ty::U64);
        f.f.mixes = mixes;
        let (e, sum) = (f.slot(8, 8), f.local(Ty::U64));
        let (at, b) = (f.arg(2), f.arg(3));
        f.store(Ty::Bool, at, 0, b);
        let swap = |on: bool, a: u32, b: u32| if on { (b, a) } else { (a, b) };
        let c = f.arg(1);
        let (yes, no) = swap((turn & 1 == 1) != (turn & 2 == 2), 2, 1);
        f.branch(0, c, yes, no);
        let not = |f: &mut Fun, v| f.i(Inst::Not { ty: Ty::Bool, a: v });
        for arm in [turn & 1, 1 - (turn & 1)] {
            if arm == 0 { let (at, n) = (f.at(e), f.arg(0)); f.store(Ty::Usize, at, 0, n) }
            else {
                let (at, v) = (f.at(e), f.arg(3));
                let v = not(&mut f, v);
                f.store(Ty::Bool, at, 0, v);
                if order % 2 == 0 || order == 5 { let v = f.load(Ty::U8, at, 0); f.store(Ty::U8, at, 0, v) }
                if order < 4 { let v = f.load(Ty::Bool, at, 0); let v = not(&mut f, v); let v = not(&mut f, v); f.store(Ty::Bool, at, 0, v) }
            }
            f.jump(0, 3);
        }
        let (to, from) = (f.arg(2), f.at(e));
        f.copy(to, from, 8);
        let c = f.arg(1);
        let (yes, no) = swap(turn & 2 == 2, 4, 5);
        f.branch(0, c, yes, no);
        for ty in [Ty::Bool, Ty::Usize] {
            let at = f.arg(2);
            let v = f.load(ty, at, 0);
            let v = f.i(Inst::Cast { from: ty, to: Ty::U64, a: v });
            f.set(sum, v);
            f.jump(0, 6);
        }
        let v = f.get(sum);
        let f = f.ret(Some(v));
        // The memory is a slot of the caller, which stays there as its address is given away.
        let mut g = Fun::new(0, &[Ty::Usize, Ty::Bool, Ty::Bool], Ty::U64);
        g.f.mixes = true;
        let m = g.slot(8, 8);
        let (at, a, b, c) = (g.at(m), g.arg(0), g.arg(1), g.arg(2));
        let r = g.call(1, &[a, b, at, c], Ty::U64);
        let g = g.ret(Some(r));
        let args: Vec<Vec<u64>> = (0..16).map(|n| vec![n * 77, n & 1, n >> 1 & 1]).collect();
        for passes in [u32::MAX, pass::PROMOTE | pass::MEMORY | pass::SIMPLIFY] {
            if let Err(e) = compare(&[g.clone(), f.clone()], g.sym, &args, Options { overflow_checks: true, passes }, 20_000) { bad.push(format!("order {order} turn {turn} mixes {mixes} passes {passes:#x}: {e}")) }
        }
    }
    assert!(bad.is_empty(), "{} wrong: {}", bad.len(), bad[0]);
}

/// More decimals beside numbers at once than there are registers stay in memory; fewer, and any number one after another, do not.
#[test]
fn many_mixed_values_at_once() {
    for (n, together) in [(12, true), (40, true), (40, false)] {
        let mut f = Fun::new(0, &[Ty::Usize, Ty::U64], Ty::U64);
        let slots: Vec<SlotId> = (0..n).map(|_| f.slot(8, 8)).collect();
        let sum = f.local(Ty::U64);
        for (k, part) in slots.chunks(if together { n } else { 1 }).enumerate() {
            let i = f.local(Ty::Usize);
            for &s in part { let (at, v) = (f.at(s), f.c(Ty::U64, 9)); f.store(Ty::U64, at, 0, v) }
            let b = k as u32 * 3;
            f.jump(b, b + 1);
            f.head(i, |f| f.u(3), b + 2, b + 3);
            for (j, &s) in part.iter().enumerate() {
                let (at, v, by) = (f.at(s), f.get(sum), f.c(Ty::U64, j as u64 + 5));
                let v = f.bin(BinOp::Xor, Ty::U64, v, by);
                let v = f.i(Inst::Cast { from: Ty::U64, to: Ty::F64, a: v });
                f.store(Ty::F64, at, 0, v);
            }
            f.next(i, b + 1);
            for &s in part {
                let at = f.at(s);
                let (v, old, k) = (f.load(Ty::U64, at, 0), f.get(sum), f.c(Ty::U64, 31));
                let pos = f.pos();
                let old = f.i(Inst::Bin { op: BinOp::Mul, ty: Ty::U64, a: old, b: k, trap: false, pos });
                let v = f.bin(BinOp::Xor, Ty::U64, old, v);
                f.set(sum, v);
            }
        }
        let v = f.get(sum);
        let f = f.ret(Some(v));
        compare(&[f.clone()], f.sym, &[vec![0, 0]], Options { overflow_checks: false, ..Options::default() }, 20_000).unwrap();
        // Right after it was decided: later passes may still find that a loop needs fewer of them.
        let mut stays = None;
        tovi_opt::optimize_traced(&f, &|_| None, Options { overflow_checks: false, ..Options::default() }, &mut |pass, f| if pass == "simplify" { stays.get_or_insert(count(f, false, |o| load(o) || store(o)) > 0); });
        assert_eq!(stays, Some(n > 16 && together), "{n} {together}");
    }
}
