//! Hand-written programs, and every operation on edge values.
#![cfg(target_arch = "aarch64")]
mod common;
use common::Builder;
use common::load::{CLOBBER1, CLOBBER8, CLOBBER16, Image, clobbers};
use common::random::{BINS, CMPS, FLOATS, INTS, Rng, TYPES};
use tovi_ir::*;
use tovi_ssa::interp::mask;
use std::process::{Command, Output};

/// Compiles the functions together, then runs each listed call and compares
/// the result, the output and any panic with the interpreter's.
fn check(funcs: &[IrFn], calls: &[(u32, Vec<u64>)]) {
    let compiled: Vec<_> = funcs.iter().map(|f| (f.sym, tovi_codegen::compile_fn(f))).collect();
    let image = Image::new(&compiled, false);
    let mut all = funcs.to_vec();
    all.extend(clobbers());
    let index: std::collections::HashMap<SymId, usize> = funcs.iter().enumerate().map(|(k, f)| (f.sym, k)).collect();
    // The interpreter searches for functions, which takes a while among thousands.
    let any_calls = funcs.iter().any(|f| f.insts.iter().any(|i| matches!(i, Inst::Call { .. })));
    for (sym, args) in calls {
        let f = &all[index[&SymId(*sym)]];
        let args = &args[..f.param_count as usize];
        let known = if any_calls { &all[..] } else { std::slice::from_ref(f) };
        let [expected, got] = common::both(&image, known, f, args, 100_000_000).expect("out of steps");
        if got != expected {
            let code = &compiled.iter().find(|c| c.0 == f.sym).unwrap().1;
            if f.insts.len() < 300 {
                println!("{:#?}\n{}", f.insts, common::disassemble(code));
            }
            panic!("fn {sym} args {args:x?}: expected {expected:x?}, got {got:x?}");
        }
    }
}

fn edges(ty: Ty) -> Vec<u64> {
    let bits = ty.bits();
    if ty == Ty::Bool {
        return vec![0, 1];
    }
    if ty == Ty::F64 {
        let mut v = vec![0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 0.1, 1e-300, 5e-324, f64::MIN_POSITIVE, 1e15, 1e300, f64::MAX, f64::INFINITY];
        // Around the limits of every integer type.
        for bits in [7, 8, 15, 16, 31, 32, 63, 64] {
            let x = 2f64.powi(bits);
            v.extend([x - 1.0, x - 0.5, x, x + 0.5, x + 1.0]);
        }
        let negative: Vec<f64> = v.iter().map(|x| -x).collect();
        v.extend(negative);
        v.push(f64::NAN);
        let mut v: Vec<u64> = v.into_iter().map(f64::to_bits).collect();
        v.sort();
        v.dedup();
        return v;
    }
    let min = 1u64 << (bits - 1);
    let mut v = vec![0, 1, 2, 3, 7, 8, 10, 31, 32, 33, 63, 64, 100, 4095, 4096, 4097, 0xFFF000, 46340, 46341, 65535, 65536];
    v.extend([min, min + 1, min - 1, min - 2, min >> 1, !0, !0 - 1, !0 - 2, !0 - 7, !0 - 4095, !0 - 4096]);
    v.extend([0x5555_5555_5555_5555, 0x1234_5678_9ABC_DEF0, 3_037_000_500, 1 << 32, (1 << 32) - 1]);
    v.iter_mut().for_each(|v| *v = mask(ty, *v));
    v.sort();
    v.dedup();
    v
}

/// Fewer decimals, because every pair becomes a function.
fn pair_edges(ty: Ty) -> Vec<u64> {
    if ty != Ty::F64 {
        return edges(ty);
    }
    let v = [0.0, 0.5, 1.0, 3.0, 0.1, 5e-324, 1e15, 1e300, f64::INFINITY];
    v.iter().flat_map(|x| [*x, -x]).chain([f64::NAN]).map(f64::to_bits).collect()
}

#[derive(Clone, Copy)]
enum Form { Params, RightConst(u64), LeftConst(u64), Consts(u64, u64) }

/// `op` applied to parameters or constants; returns its result.
fn two_operands(sym: u32, tys: [Ty; 2], ret: Ty, form: Form, op: impl Fn(&mut Builder, Value, Value) -> Value) -> IrFn {
    let mut b = Builder::new(sym, &tys, ret);
    let konst = |b: &mut Builder, ty, bits| b.push(Inst::Const { ty, bits });
    let (x, y) = match form {
        Form::Params => (b.get(Local(0)), b.get(Local(1))),
        Form::RightConst(c) => (b.get(Local(0)), konst(&mut b, tys[1], c)),
        Form::LeftConst(c) => (konst(&mut b, tys[0], c), b.get(Local(1))),
        Form::Consts(c, d) => (konst(&mut b, tys[0], c), konst(&mut b, tys[1], d)),
    };
    let v = op(&mut b, x, y);
    b.ret(v);
    b.finish()
}

/// Runs `op` on all pairs of edge values, in every form.
fn all_pairs(tys: [Ty; 2], ret: Ty, op: impl Fn(&mut Builder, Value, Value) -> Value) {
    let (left, right) = (pair_edges(tys[0]), pair_edges(tys[1]));
    let mut funcs = vec![two_operands(0, tys, ret, Form::Params, &op)];
    let mut calls = vec![];
    for &a in &left {
        for &b in &right {
            calls.push((0, vec![a, b]));
        }
    }
    for &c in &right {
        let sym = funcs.len() as u32;
        funcs.push(two_operands(sym, tys, ret, Form::RightConst(c), &op));
        calls.extend(left.iter().map(|&a| (sym, vec![a, 99])));
    }
    for &c in &left {
        let sym = funcs.len() as u32;
        funcs.push(two_operands(sym, tys, ret, Form::LeftConst(c), &op));
        calls.extend(right.iter().map(|&b| (sym, vec![99, b])));
        for &d in &right {
            let sym = funcs.len() as u32;
            funcs.push(two_operands(sym, tys, ret, Form::Consts(c, d), &op));
            calls.push((sym, vec![0, 0]));
        }
    }
    check(&funcs, &calls);
}

#[test]
fn every_binary_operation() {
    for ty in INTS {
        for op in BINS {
            for trap in [true, false] {
                let right = if matches!(op, BinOp::Shl | BinOp::Shr) { Ty::U64 } else { ty };
                all_pairs([ty, right], ty, |b, x, y| b.bin(op, ty, x, y, trap));
            }
        }
    }
    for op in FLOATS {
        all_pairs([Ty::F64, Ty::F64], Ty::F64, |b, x, y| b.bin(op, Ty::F64, x, y, false));
    }
    for op in [BinOp::And, BinOp::Or, BinOp::Xor] {
        all_pairs([Ty::Bool, Ty::Bool], Ty::Bool, |b, x, y| b.bin(op, Ty::Bool, x, y, false));
    }
}

/// Two operations in a row, where the second can absorb the first.
#[test]
fn folded_operations() {
    for ty in INTS {
        for op in [BinOp::Add, BinOp::Sub, BinOp::And, BinOp::Or, BinOp::Xor] {
            for trap in [false, true] {
                for swap in [false, true] {
                    all_pairs([ty, ty], ty, |b, x, y| {
                        let v = b.bin(BinOp::Mul, ty, x, y, false);
                        let x = b.get(Local(0));
                        if swap { b.bin(op, ty, x, v, trap) } else { b.bin(op, ty, v, x, trap) }
                    });
                    // By a power of two, which is a shift.
                    all_pairs([ty, ty], ty, |b, x, y| {
                        let k = b.konst(ty, 8);
                        let v = b.bin(BinOp::Mul, ty, y, k, false);
                        if swap { b.bin(op, ty, x, v, trap) } else { b.bin(op, ty, v, x, trap) }
                    });
                    for (shift, by) in [(BinOp::Shl, 1), (BinOp::Shr, 5), (BinOp::Shl, 31), (BinOp::Shr, 31)] {
                        all_pairs([ty, ty], ty, |b, x, y| {
                            let by = b.konst(Ty::U64, by);
                            let v = b.bin(shift, ty, y, by, false);
                            if swap { b.bin(op, ty, x, v, trap) } else { b.bin(op, ty, v, x, trap) }
                        });
                    }
                }
            }
        }
    }
}

#[test]
fn every_comparison() { check_every_comparison(&TYPES, &CMPS) }

#[test]
#[ignore = "subset for quick.sh"]
fn quick_every_comparison() { check_every_comparison(&[Ty::U32, Ty::F64], &[CmpOp::Ne, CmpOp::Ge]) }

fn check_every_comparison(types: &[Ty], ops: &[CmpOp]) {
    for &ty in types {
        for &op in ops {
            all_pairs([ty, ty], Ty::Bool, |b, x, y| b.cmp(op, ty, x, y));
            // The negation, through a branch.
            all_pairs([ty, ty], Ty::I32, |b, x, y| {
                let c = b.cmp(op, ty, x, y);
                branch_on(b, c)
            });
            all_pairs([ty, ty], Ty::I32, |b, x, y| {
                let c = b.cmp(op, ty, x, y);
                let c = b.push(Inst::Not { ty: Ty::Bool, a: c });
                branch_on(b, c)
            });
            // Used twice, with something that changes the flags between.
            all_pairs([ty, ty], Ty::Bool, |b, x, y| {
                let c = b.cmp(op, ty, x, y);
                let d = b.cmp(CmpOp::Lt, ty, y, x);
                let e = b.bin(BinOp::Xor, Ty::Bool, c, d, false);
                b.bin(BinOp::And, Ty::Bool, e, c, false)
            });
        }
    }
}

/// Ends the block with a branch; the result is 10 or 20.
fn branch_on(b: &mut Builder, c: Value) -> Value {
    let l = b.local(Ty::I32);
    let (then, els, join) = (b.block(), b.block(), b.block());
    b.branch(c, then, els);
    for (blk, n) in [(then, 10), (els, 20)] {
        b.begin(blk);
        let v = b.konst(Ty::I32, n);
        b.set(l, v);
        b.end(Term::Jump(join));
    }
    b.begin(join);
    b.get(l)
}

#[test]
fn every_unary_operation() {
    let one = |ty: Ty, ret: Ty, op: &dyn Fn(&mut Builder, Value) -> Value| {
        let mut funcs = vec![];
        let mut calls = vec![];
        for v in edges(ty) {
            for from_const in [true, false] {
                let sym = funcs.len() as u32;
                let mut b = Builder::new(sym, &[ty], ret);
                let x = if from_const { b.push(Inst::Const { ty, bits: v }) } else { b.get(Local(0)) };
                let r = op(&mut b, x);
                b.ret(r);
                funcs.push(b.finish());
                calls.push((sym, vec![v]));
            }
        }
        check(&funcs, &calls);
    };
    for op in [FloatOp::Sqrt, FloatOp::Abs, FloatOp::Floor, FloatOp::Ceil, FloatOp::Trunc, FloatOp::Round] {
        one(Ty::F64, Ty::F64, &|b, a| b.push(Inst::Float { op, ty: Ty::F64, a }));
    }
    for ty in TYPES {
        if ty != Ty::F64 {
            one(ty, ty, &|b, a| b.push(Inst::Not { ty, a }));
        }
        if ty.is_signed() || ty == Ty::F64 {
            for trap in [true, false] {
                one(ty, ty, &|b, a| {
                    let pos = b.pos();
                    b.push(Inst::Neg { ty, a, trap, pos })
                });
            }
        }
        for to in TYPES {
            if (ty == Ty::Bool || to == Ty::Bool) && (ty == Ty::F64 || to == Ty::F64) || to == Ty::Bool && ty != Ty::Bool {
                continue;
            }
            one(ty, to, &|b, a| b.push(Inst::Cast { from: ty, to, a }));
            // Chains, where the upper half of a register could go stale.
            for last in INTS {
                one(ty, last, &|b, a| {
                    let a = b.push(Inst::Cast { from: ty, to, a });
                    b.push(Inst::Cast { from: to, to: last, a })
                });
            }
        }
    }
    // The product of a 32-bit multiplication is computed in 64 bits.
    all_pairs([Ty::I32, Ty::I32], Ty::U64, |b, x, y| {
        let v = b.bin(BinOp::Mul, Ty::I32, x, y, true);
        let v = b.push(Inst::Cast { from: Ty::I32, to: Ty::U32, a: v });
        b.push(Inst::Cast { from: Ty::U32, to: Ty::U64, a: v })
    });
}

#[test]
fn printing_values() {
    for ty in TYPES {
        let mut funcs = vec![];
        let mut calls = vec![];
        for v in edges(ty) {
            let sym = funcs.len() as u32;
            let mut b = Builder::new(sym, &[ty], Ty::Unit);
            let text = b.str("100%d ✓ ");
            let a = b.get(Local(0));
            let c = b.push(Inst::Const { ty, bits: v });
            for _ in 0..11 {
                b.push(Inst::PrintVal { ty, a });
                b.push(Inst::PrintStr(text));
                b.push(Inst::PrintVal { ty, a: c });
            }
            b.end(Term::Return(None));
            funcs.push(b.finish());
            calls.push((sym, vec![v]));
        }
        check(&funcs, &calls);
    }
}

/// The text and its length, and something that lives across the call.
#[test]
fn formatting() {
    for ty in TYPES {
        let mut funcs = vec![];
        let mut calls = vec![];
        for v in edges(ty) {
            let sym = funcs.len() as u32;
            let mut b = Builder::new(sym, &[ty, Ty::U64], Ty::Usize);
            let bufs = [0, 0, 0, 7].map(|digits| b.slot(FORMAT_ROOM + digits, 1));
            let (a, kept) = (b.get(Local(0)), b.get(Local(1)));
            let c = b.push(Inst::Const { ty, bits: v });
            let mut total = b.konst(Ty::Usize, 0);
            for (k, slot) in bufs.into_iter().enumerate() {
                let buf = b.push(Inst::SlotAddr(slot));
                let len = match k {
                    0 | 1 => b.push(Inst::Format { ty, a, debug: k == 1, buf }),
                    2 => b.push(Inst::Format { ty, a: c, debug: true, buf }),
                    _ if ty == Ty::F64 => b.push(Inst::FormatFixed { a, digits: 7, buf }),
                    _ => continue,
                };
                b.push(Inst::PrintBytes { addr: buf, len });
                total = b.bin(BinOp::Add, Ty::Usize, total, len, false);
            }
            b.push(Inst::PrintVal { ty: Ty::U64, a: kept });
            b.ret(total);
            funcs.push(b.finish());
            calls.push((sym, vec![v, 77]));
        }
        check(&funcs, &calls);
    }
}

fn fib(sym: u32) -> IrFn {
    let mut b = Builder::new(sym, &[Ty::U64], Ty::U64);
    let (base, rec) = (b.block(), b.block());
    let n = b.get(Local(0));
    let two = b.konst(Ty::U64, 2);
    let c = b.cmp(CmpOp::Lt, Ty::U64, n, two);
    b.branch(c, base, rec);
    b.begin(base);
    let n = b.get(Local(0));
    b.ret(n);
    b.begin(rec);
    let mut parts = vec![];
    for k in [1, 2] {
        let n = b.get(Local(0));
        let k = b.konst(Ty::U64, k);
        let n = b.bin(BinOp::Sub, Ty::U64, n, k, true);
        parts.push(b.call(sym, vec![n], Ty::U64));
    }
    let v = b.bin(BinOp::Add, Ty::U64, parts[0], parts[1], true);
    b.ret(v);
    b.finish()
}

#[test]
fn printing_decimals() {
    let mut funcs = vec![];
    let mut calls = vec![];
    for (n, v) in edges(Ty::F64).into_iter().enumerate() {
        let mut b = Builder::new(n as u32, &[Ty::F64, Ty::I16, Ty::Bool], Ty::F64);
        let texts = [", ", "%s 100%\n", "bytes \0 and %d"].map(|t| b.str(t));
        for k in 0..12 {
            let a = if k % 5 == 4 { b.push(Inst::Const { ty: Ty::F64, bits: v }) } else { b.get(Local(0)) };
            if k % 3 == 2 { b.push(Inst::PrintVal { ty: Ty::F64, a }) } else { b.push(Inst::PrintFixed { a, digits: k }) };
            b.push(Inst::PrintStr(texts[0]));
            for (ty, l) in [(Ty::I16, Local(1)), (Ty::Bool, Local(2))] {
                let a = b.get(l);
                b.push(Inst::PrintVal { ty, a });
            }
            b.push(Inst::PrintStr(texts[1]));
            if k % 4 == 1 {
                let addr = b.push(Inst::StrAddr(texts[2]));
                let len = b.konst(Ty::Usize, 14);
                b.push(Inst::PrintBytes { addr, len });
            }
        }
        let a = b.get(Local(0));
        b.ret(a);
        funcs.push(b.finish());
        calls.push((n as u32, vec![v, 0xFFFE, 1]));
    }
    check(&funcs, &calls);
}

#[test]
fn recursion() {
    check(&[fib(0)], &[(0, vec![20])]);
}

#[test]
fn a_get_keeps_the_value_from_before_a_set() {
    for extra_locals in [0, 40] {
        // Swap two locals without a third, and use the old values afterwards.
        let mut b = Builder::new(0, &[Ty::I64, Ty::I64], Ty::I64);
        let more: Vec<Local> = (0..extra_locals)
            .map(|k| {
                let l = b.local(Ty::I64);
                let v = b.konst(Ty::I64, k * k);
                b.set(l, v);
                l
            })
            .collect();
        let (x, y) = (b.get(Local(0)), b.get(Local(1)));
        b.set(Local(0), y);
        b.set(Local(1), x);
        let three = b.konst(Ty::I64, 3);
        b.set(Local(0), three);
        let mut s = b.bin(BinOp::Sub, Ty::I64, x, y, true);
        for l in [Local(0), Local(1)].into_iter().chain(more.iter().copied()).chain(more.iter().copied()) {
            let v = b.get(l);
            b.set(l, three);
            let old = b.bin(BinOp::Mul, Ty::I64, s, three, false);
            s = b.bin(BinOp::Add, Ty::I64, old, v, false);
        }
        b.ret(s);
        check(&[b.finish()], &[(0, vec![5, 7]), (0, vec![!0, 1 << 40])]);
    }
}

#[test]
fn arguments_in_every_order() {
    // Random permutations and repeats of 8 parameters, passed on.
    let mut r = Rng(1);
    let mut funcs = vec![];
    let mut calls = vec![];
    for sym in 0..500 {
        let mut b = Builder::new(sym, &[Ty::U64; 8], Ty::U64);
        let params: Vec<Value> = (0..8).map(|p| b.get(Local(p))).collect();
        let args = (0..8).map(|k| if r.one_in(9) { b.konst(Ty::U64, k) } else { r.pick(&params) }).collect();
        let v = b.call(CLOBBER8, args, Ty::U64);
        let v = if r.one_in(2) { b.bin(BinOp::Xor, Ty::U64, v, params[r.below(8)], false) } else { v };
        b.ret(v);
        funcs.push(b.finish());
        calls.push((sym, (1..9).map(|k| k * 0x1_0001).collect()));
    }
    check(&funcs, &calls);
}

#[test]
fn arguments_of_both_kinds_in_every_order() {
    // The kinds take turns in different ways, and constants, repeats and
    // cycles are in between.
    let mut r = Rng(2);
    let mut funcs = vec![];
    let mut calls = vec![];
    for sym in 0..500 {
        let mut left = [8, 8];
        let types: Vec<Ty> = (0..16)
            .map(|_| {
                let k = if left[0] == 0 { 1 } else if left[1] == 0 { 0 } else { r.below(2) };
                left[k] -= 1;
                [Ty::U64, Ty::F64][k]
            })
            .collect();
        let mut b = Builder::new(sym, &types, Ty::F64);
        let all: Vec<Value> = (0..16).map(|p| b.get(Local(p))).collect();
        let of = |ty: Ty| (0..16).filter(|&p| types[p] == ty).map(|p| all[p]).collect::<Vec<Value>>();
        let mut args = vec![];
        for (ty, values) in [(Ty::U64, of(Ty::U64)), (Ty::F64, of(Ty::F64))] {
            let few = r.one_in(3);
            for k in 0..8 {
                args.push(if r.one_in(9) {
                    b.push(Inst::Const { ty, bits: if ty == Ty::F64 { (k as f64 * 1.1).to_bits() } else { k } })
                } else if few {
                    values[r.below(2)]
                } else {
                    r.pick(&values)
                });
            }
        }
        let v = b.call(CLOBBER16, args.clone(), Ty::F64);
        let w = if r.one_in(2) { b.call(CLOBBER16, args, Ty::F64) } else { r.pick(&of(Ty::F64)) };
        let v = b.bin(BinOp::Sub, Ty::F64, v, w, false);
        b.ret(v);
        let f = b.finish();
        calls.push((sym, (1..17).zip(&f.locals).map(|(k, &ty)| if ty == Ty::F64 { (k as f64).to_bits() } else { k }).collect()));
        funcs.push(f);
    }
    check(&funcs, &calls);
}

#[test]
fn c_functions() {
    use CFn::*;
    let mut funcs = vec![];
    let mut calls = vec![];
    for c in [Sin, Cos, Tan, Exp, Ln, Log2, Log10, Pow, Atan2] {
        let n = c.sig().0.len();
        let mut b = Builder::new(c as u32, c.sig().0, Ty::F64);
        let args: Vec<Value> = (0..n).map(|p| b.get(Local(p as u32))).collect();
        let v = b.push(Inst::CallC { f: c, args: args.clone() });
        let v = b.bin(BinOp::Mul, Ty::F64, v, args[0], false);
        b.ret(v);
        funcs.push(b.finish());
        for x in edges(Ty::F64) {
            for y in if n == 2 { edges(Ty::F64) } else { vec![0] } {
                calls.push((c as u32, vec![x, y]));
            }
        }
    }
    // p = realloc(malloc(64), 128) after memset and memcpy; memmove within it;
    // the result has the sign of a memcmp.
    let mut b = Builder::new(100, &[Ty::I32, Ty::Usize], Ty::I32);
    let p = b.local(Ty::Usize);
    let k = |b: &mut Builder, v| b.konst(Ty::Usize, v);
    let c = |b: &mut Builder, f, args: &[Value]| b.push(Inst::CallC { f, args: args.to_vec() });
    let size = k(&mut b, 64);
    let v = c(&mut b, Malloc, &[size]);
    b.set(p, v);
    let (at, fill) = (b.get(p), b.get(Local(0)));
    c(&mut b, Memset, &[at, fill, size]);
    let size = k(&mut b, 128);
    let v = c(&mut b, Realloc, &[at, size]);
    b.set(p, v);
    let (at, half) = (b.get(p), k(&mut b, 64));
    let upper = b.bin(BinOp::Add, Ty::Usize, at, half, false);
    c(&mut b, Memcpy, &[upper, at, half]);
    let index = b.get(Local(1));
    let place = b.bin(BinOp::Add, Ty::Usize, at, index, false);
    let x = b.konst(Ty::U8, 0x41);
    b.store(Ty::U8, place, 0, x);
    let (to, n) = (b.bin(BinOp::Add, Ty::Usize, at, half, false), k(&mut b, 60));
    let to = b.bin(BinOp::Sub, Ty::Usize, to, half, false);
    let from = b.bin(BinOp::Add, Ty::Usize, to, half, false);
    let four = k(&mut b, 4);
    let from = b.bin(BinOp::Sub, Ty::Usize, from, n, false);
    c(&mut b, Memmove, &[to, from, four]);
    let order = c(&mut b, Memcmp, &[at, upper, half]);
    c(&mut b, Free, &[at]);
    let zero = b.konst(Ty::I32, 0);
    let less = b.cmp(CmpOp::Lt, Ty::I32, order, zero);
    let more = b.cmp(CmpOp::Gt, Ty::I32, order, zero);
    let less = b.push(Inst::Cast { from: Ty::Bool, to: Ty::I32, a: less });
    let more = b.push(Inst::Cast { from: Ty::Bool, to: Ty::I32, a: more });
    let v = b.bin(BinOp::Sub, Ty::I32, more, less, true);
    b.ret(v);
    funcs.push(b.finish());
    for fill in [0, 0x41, 0x80, 0xFFFF_FFFF] {
        for at in [0, 5, 64, 127] {
            calls.push((100, vec![fill, at]));
        }
    }
    check(&funcs, &calls);
}

/// Every type at offsets on both sides of the limits of every addressing form,
/// from a slot, from an address in a register, and with an index.
#[test]
fn memory_addresses() {
    let mut funcs = vec![];
    let mut calls = vec![];
    for ty in TYPES {
        let size = ty.size() as i64;
        let bits = if ty == Ty::Bool { 1 } else { mask(ty, 0xC03E_8D3A_5B7C_91E2) };
        for near in [0, 256, 4096 * size, 1 << 12, 1 << 15, 1 << 24, 5000 * 4096] {
            for off in [near - 3 * size, near - size, near, near + size, near + 8 * size] {
                // The interpreter is slow with big slots, so not many of those.
                if off < 0 || near > 1 << 20 && !(matches!(ty, Ty::U8 | Ty::I16 | Ty::F64) && (near..=near + size).contains(&off)) {
                    continue;
                }
                let sym = funcs.len() as u32;
                let mut b = Builder::new(sym, &[ty, Ty::Usize], ty);
                // The first makes the offset of the second odd.
                let (small, big) = (b.slot(size as u32, size as u32), b.slot((off + 64) as u32, size as u32));
                let p = b.local(Ty::Usize);
                let base = b.push(Inst::SlotAddr(big));
                b.set(p, base);
                let a = b.get(Local(0));
                let direct = b.push(Inst::SlotAddr(big));
                b.store(ty, direct, off as i32, a);
                let mut sum = b.konst(Ty::U64, 0);
                for form in 0..8 {
                    let addr = if form % 2 == 0 { b.push(Inst::SlotAddr(big)) } else { b.get(p) };
                    let (index, part) = (b.get(Local(1)), b.konst(Ty::Usize, off));
                    let (addr, rest) = match form / 2 {
                        0 => (b.bin(BinOp::Add, Ty::Usize, addr, part, false), 0),
                        1 => {
                            // The index is 3, in units of the size.
                            let by = b.konst(Ty::U64, size.trailing_zeros() as i64);
                            let index = b.bin(BinOp::Shl, Ty::Usize, index, by, false);
                            (b.bin(BinOp::Add, Ty::Usize, addr, index, false), off - 3 * size)
                        }
                        2 => {
                            let k = b.konst(Ty::Usize, 16);
                            let index = b.bin(BinOp::Mul, Ty::Usize, index, k, false);
                            (b.bin(BinOp::Add, Ty::Usize, index, addr, false), off - 48)
                        }
                        _ => (b.bin(BinOp::Add, Ty::Usize, addr, index, false), off - 3),
                    };
                    let v = b.load(ty, addr, rest as i32);
                    let s = b.push(Inst::SlotAddr(small));
                    b.store(ty, s, 0, v);
                    // The rest of the register matters too.
                    let v = b.load(ty, s, 0);
                    let v = if ty == Ty::F64 { v } else { b.push(Inst::Cast { from: ty, to: Ty::U64, a: v }) };
                    let v = if ty == Ty::F64 { b.cmp(CmpOp::Eq, ty, v, a) } else { v };
                    let from = if ty == Ty::F64 { Ty::Bool } else { Ty::U64 };
                    let v = b.push(Inst::Cast { from, to: Ty::U64, a: v });
                    sum = b.bin(BinOp::Add, Ty::U64, sum, v, false);
                }
                b.push(Inst::PrintVal { ty: Ty::U64, a: sum });
                let addr = b.get(p);
                let c = b.push(Inst::Const { ty, bits });
                b.store(ty, addr, off as i32, c);
                let v = b.load(ty, addr, off as i32);
                b.ret(v);
                funcs.push(b.finish());
                calls.push((sym, vec![bits, 3]));
            }
        }
    }
    // Test threads have small stacks.
    std::thread::Builder::new().stack_size(64 << 20).spawn(move || check(&funcs, &calls)).unwrap().join().unwrap();
}

#[test]
fn copies_of_every_size() {
    let mut funcs = vec![];
    let mut calls = vec![];
    for size in (0..=70).chain([127, 128, 129, 200, 5000]) {
        for (form, align) in [(0, 1), (1, 1), (2, 1), (3, 8), (4, 2)] {
            let sym = funcs.len() as u32;
            let mut b = Builder::new(sym, &[Ty::Usize], Ty::U64);
            let (from, to) = (b.slot(size + 40, align), b.slot(size + 40, 1));
            // Fill both, copy, and hash the target: nothing next to it may change.
            let bytes: String = (0..size + 40).map(|k| (b'!' + (k * 7 % 90) as u8) as char).collect();
            let text = b.str(&bytes);
            let (a, p) = (b.push(Inst::SlotAddr(from)), b.push(Inst::StrAddr(text)));
            b.push(Inst::Copy { to: a, from: p, size: size + 40, align: 1 });
            let (a, fill, n) = (b.push(Inst::SlotAddr(to)), b.konst(Ty::I32, 1), b.konst(Ty::Usize, size as i64 + 40));
            b.push(Inst::CallC { f: CFn::Memset, args: vec![a, fill, n] });
            let (mut x, mut y) = (b.push(Inst::SlotAddr(from)), b.push(Inst::SlotAddr(to)));
            for (at, off) in [(&mut x, form * 5 % 16), (&mut y, form)] {
                let off = b.konst(Ty::Usize, off);
                *at = b.bin(BinOp::Add, Ty::Usize, *at, off, false);
                if form >= 2 {
                    let index = b.get(Local(0));
                    let four = b.konst(Ty::U64, 2);
                    let index = if form == 4 { b.bin(BinOp::Shl, Ty::Usize, index, four, false) } else { index };
                    *at = b.bin(BinOp::Add, Ty::Usize, *at, index, false);
                }
            }
            let live = b.load(Ty::U8, p, 3);
            b.push(Inst::Copy { to: y, from: x, size, align: 1 });
            let mut h = b.push(Inst::Cast { from: Ty::U8, to: Ty::U64, a: live });
            let k = b.konst(Ty::U64, 1_000_003);
            for at in (0..size + 40).step_by(if size > 1000 { 7 } else { 1 }) {
                let v = b.load(Ty::U8, a, at as i32);
                let v = b.push(Inst::Cast { from: Ty::U8, to: Ty::U64, a: v });
                h = b.bin(BinOp::Mul, Ty::U64, h, k, false);
                h = b.bin(BinOp::Xor, Ty::U64, h, v, false);
            }
            b.ret(h);
            funcs.push(b.finish());
            calls.push((sym, vec![5]));
        }
    }
    check(&funcs, &calls);
}

#[test]
fn bounds_checks() {
    all_pairs([Ty::Usize, Ty::Usize], Ty::Usize, |b, index, len| {
        let pos = b.pos();
        b.push(Inst::Bounds { index, len, pos });
        b.bin(BinOp::Sub, Ty::Usize, len, index, true)
    });
    // From other registers, such as x4 and x0 in the wrong order.
    let (mut funcs, mut calls) = (vec![], vec![]);
    for p in 0..8 {
        for q in 0..8 {
            let mut b = Builder::new(p * 8 + q, &[Ty::Usize; 8], Ty::Usize);
            let (index, len) = (b.get(Local(p)), b.get(Local(q)));
            let pos = b.pos();
            b.push(Inst::Bounds { index, len, pos });
            b.ret(index);
            funcs.push(b.finish());
            calls.push((p * 8 + q, (0..8).collect()));
        }
    }
    check(&funcs, &calls);
}

/// Decimals under pressure: more values and locals than registers, across calls.
#[test]
fn many_decimals() {
    for calls in [false, true] {
        for count in [6, 12, 40] {
            let mut b = Builder::new(0, &[Ty::F64, Ty::U64], Ty::F64);
            let locals: Vec<Local> = (0..count)
                .map(|k| {
                    let (l, v) = (b.local(Ty::F64), b.float(k as f64 * 0.7));
                    b.set(l, v);
                    l
                })
                .collect();
            let (header, body, exit) = (b.block(), b.block(), b.block());
            b.end(Term::Jump(header));
            b.depth += 1;
            b.begin(header);
            let (n, zero) = (b.get(Local(1)), b.konst(Ty::U64, 0));
            let c = b.cmp(CmpOp::Gt, Ty::U64, n, zero);
            b.branch(c, body, exit);
            b.begin(body);
            let mut values = vec![];
            for (k, &l) in locals.iter().enumerate() {
                let (x, y) = (b.get(l), b.get(locals[(k * 5 + 1) % locals.len()]));
                let half = b.float(0.5);
                let v = b.bin(BinOp::Mul, Ty::F64, x, half, false);
                let v = b.bin(BinOp::Add, Ty::F64, v, y, false);
                values.push(v);
                if calls && k % 5 == 2 {
                    let y = b.float(3.7);
                    values.push(b.bin(BinOp::Rem, Ty::F64, v, y, false));
                }
                if k % 2 == 0 {
                    b.set(l, v);
                }
            }
            let mut s = b.get(Local(0));
            for v in values {
                let t = b.bin(BinOp::Div, Ty::F64, s, v, false);
                s = b.bin(BinOp::Sub, Ty::F64, v, t, false);
            }
            b.set(Local(0), s);
            let (n, one) = (b.get(Local(1)), b.konst(Ty::U64, 1));
            let n = b.bin(BinOp::Sub, Ty::U64, n, one, true);
            b.set(Local(1), n);
            b.end(Term::Jump(header));
            b.depth -= 1;
            b.begin(exit);
            let mut s = b.get(Local(0));
            for l in locals {
                let v = b.get(l);
                s = b.bin(BinOp::Add, Ty::F64, s, v, false);
            }
            b.ret(s);
            check(&[b.finish()], &[(0, vec![1.25f64.to_bits(), 0]), (0, vec![1.25f64.to_bits(), 5])]);
        }
    }
}

#[test]
fn many_values_live_across_calls() {
    let mut b = Builder::new(0, &[Ty::U64], Ty::U64);
    let mut live = vec![];
    for k in 0..60 {
        let x = b.get(Local(0));
        let k = b.konst(Ty::U64, k);
        let v = b.bin(BinOp::Add, Ty::U64, x, k, false);
        live.push(b.call(CLOBBER1, vec![v], Ty::U64));
        live.push(v);
    }
    let mut h = b.konst(Ty::U64, 1);
    for v in live {
        let k = b.konst(Ty::U64, 1_000_003);
        h = b.bin(BinOp::Mul, Ty::U64, h, k, false);
        h = b.bin(BinOp::Xor, Ty::U64, h, v, false);
    }
    b.ret(h);
    check(&[b.finish()], &[(0, vec![12345])]);
}

#[test]
fn nested_loops_with_many_locals() {
    // for i { for j { for k { all locals change } } }
    for calls in [false, true] {
        for count in [3, 12, 30] {
            let mut b = Builder::new(0, &[Ty::U32], Ty::U32);
            let locals: Vec<Local> = (0..count)
                .map(|k| {
                    let l = b.local(Ty::U32);
                    let v = b.konst(Ty::U32, k);
                    b.set(l, v);
                    l
                })
                .collect();
            let mut open = vec![];
            for _ in 0..3 {
                let n = b.local(Ty::U32);
                let zero = b.konst(Ty::U32, 0);
                b.set(n, zero);
                let (header, body, exit) = (b.block(), b.block(), b.block());
                b.end(Term::Jump(header));
                b.depth += 1;
                b.begin(header);
                let (v, limit) = (b.get(n), b.get(Local(0)));
                let c = b.cmp(CmpOp::Lt, Ty::U32, v, limit);
                b.branch(c, body, exit);
                b.begin(body);
                open.push((n, header, exit));
            }
            for (k, &l) in locals.iter().enumerate() {
                let (v, w) = (b.get(l), b.get(locals[(k + 1) % locals.len()]));
                let v = b.bin(BinOp::Mul, Ty::U32, v, w, false);
                let mut v = b.bin(BinOp::Add, Ty::U32, v, w, false);
                if calls && k % 4 == 0 {
                    let a = b.push(Inst::Cast { from: Ty::U32, to: Ty::U64, a: v });
                    let a = b.call(CLOBBER1, vec![a], Ty::U64);
                    v = b.push(Inst::Cast { from: Ty::U64, to: Ty::U32, a });
                }
                b.set(l, v);
            }
            while let Some((n, header, exit)) = open.pop() {
                let v = b.get(n);
                let one = b.konst(Ty::U32, 1);
                let v = b.bin(BinOp::Add, Ty::U32, v, one, true);
                b.set(n, v);
                b.end(Term::Jump(header));
                b.depth -= 1;
                b.begin(exit);
            }
            let mut h = b.konst(Ty::U32, 0);
            for l in locals {
                let v = b.get(l);
                h = b.bin(BinOp::Xor, Ty::U32, h, v, false);
            }
            b.ret(h);
            check(&[b.finish()], &[(0, vec![0]), (0, vec![1]), (0, vec![6])]);
        }
    }
}

#[test]
fn three_thousand_calls_in_a_row() {
    let mut b = Builder::new(0, &[], Ty::U64);
    let total = b.local(Ty::U64);
    let zero = b.konst(Ty::U64, 0);
    b.set(total, zero);
    for k in 0..3000 {
        let l = b.local(Ty::U64);
        let k = b.konst(Ty::U64, k);
        let v = b.call(CLOBBER1, vec![k], Ty::U64);
        b.set(l, v);
        let (t, v) = (b.get(total), b.get(l));
        let t = b.bin(BinOp::Add, Ty::U64, t, v, true);
        b.set(total, t);
    }
    let t = b.get(total);
    b.ret(t);
    check(&[b.finish()], &[(0, vec![])]);
}

/// 9,000 locals that are all live at once, so slot offsets pass 32,760 and the
/// frame has several pages.
#[test]
fn huge_frame() {
    for calls in [false, true] {
        let mut b = Builder::new(0, &[Ty::U64], Ty::U64);
        let locals: Vec<Local> = (0..9000).map(|_| b.local(Ty::U64)).collect();
        for (k, &l) in locals.iter().enumerate() {
            let x = b.get(Local(0));
            let k = b.konst(Ty::U64, k as i64 * 77);
            let v = b.bin(BinOp::Mul, Ty::U64, x, k, false);
            b.set(l, v);
        }
        let mut h = b.konst(Ty::U64, 0);
        for (k, &l) in locals.iter().enumerate() {
            let v = b.get(l);
            let c = b.konst(Ty::U64, 0x1_2345_6789);
            b.set(l, c);
            h = b.bin(BinOp::Xor, Ty::U64, v, h, false);
            h = b.bin(BinOp::Sub, Ty::U64, c, h, false);
            if calls && k % 100 == 0 {
                h = b.call(CLOBBER1, vec![h], Ty::U64);
            }
            // The old value again, after the slot has changed.
            h = b.bin(BinOp::Add, Ty::U64, h, v, false);
        }
        for &l in &locals {
            let v = b.get(l);
            h = b.bin(BinOp::Add, Ty::U64, h, v, false);
        }
        // Pressure, so that spill slots lie beyond the limit too.
        let many: Vec<Value> = (0..40)
            .map(|k| {
                let k = b.konst(Ty::U64, k);
                b.bin(BinOp::Add, Ty::U64, h, k, false)
            })
            .collect();
        for v in many {
            h = b.bin(BinOp::Xor, Ty::U64, h, v, false);
            h = b.bin(BinOp::Sub, Ty::U64, h, v, false);
        }
        b.ret(h);
        check(&[b.finish()], &[(0, vec![3])]);
    }
}

/// Over 1 MB of code inside a loop: conditional branches cannot span it.
#[test]
fn huge_function() {
    let mut b = Builder::new(0, &[Ty::U64, Ty::U64], Ty::U64);
    let n = b.local(Ty::U64);
    let zero = b.konst(Ty::U64, 0);
    b.set(n, zero);
    let (header, exit) = (b.block(), b.block());
    b.end(Term::Jump(header));
    b.begin(header);
    let first = b.block();
    let (v, two) = (b.get(n), b.konst(Ty::U64, 2));
    let c = b.cmp(CmpOp::Lt, Ty::U64, v, two);
    b.branch(c, first, exit);
    b.begin(first);
    for k in 0..30_000 {
        // if x & 1 == 0 { x += k } else { x = x / 3 ^ k }, checked.
        let (then, els, join) = (b.block(), b.block(), b.block());
        let (x, one) = (b.get(Local(0)), b.konst(Ty::U64, 1));
        let bit = b.bin(BinOp::And, Ty::U64, x, one, false);
        let zero = b.konst(Ty::U64, 0);
        let c = b.cmp(CmpOp::Eq, Ty::U64, bit, zero);
        b.branch(c, then, els);
        b.begin(then);
        let (x, c) = (b.get(Local(0)), b.konst(Ty::U64, k));
        let v = b.bin(BinOp::Add, Ty::U64, x, c, true);
        b.set(Local(0), v);
        b.end(Term::Jump(join));
        b.begin(els);
        let (x, y) = (b.get(Local(0)), b.get(Local(1)));
        let v = b.bin(BinOp::Div, Ty::U64, x, y, true);
        let c = b.konst(Ty::U64, k);
        let v = b.bin(BinOp::Xor, Ty::U64, v, c, false);
        b.set(Local(0), v);
        b.end(Term::Jump(join));
        b.begin(join);
    }
    let (v, one) = (b.get(n), b.konst(Ty::U64, 1));
    let v = b.bin(BinOp::Add, Ty::U64, v, one, true);
    b.set(n, v);
    b.end(Term::Jump(header));
    b.begin(exit);
    let v = b.get(Local(0));
    b.ret(v);
    let f = b.finish();
    assert!(tovi_codegen::compile_fn(&f).code.byte_len() > 1 << 20);
    check(&[f], &[(0, vec![1 << 40, 3]), (0, vec![!0 - 1, 3]), (0, vec![7, 0])]);
}

/// `loop { if n == 0 { return total } n -= 1; total = g(total) ^ n }` where the
/// loop starts at the entry block. `detour`: the jump back sits in a block that
/// comes before the only jump to it.
#[test]
fn entry_block_is_a_loop_header() {
    for detour in [false, true] {
        let mut b = Builder::new(0, &[Ty::U64, Ty::U64], Ty::U64);
        let (entry, out, body, back) = (BlockId(0), b.block(), b.block(), b.block());
        let (n, zero) = (b.get(Local(0)), b.konst(Ty::U64, 0));
        let c = b.cmp(CmpOp::Eq, Ty::U64, n, zero);
        b.branch(c, out, body);
        b.begin(out);
        let v = b.get(Local(1));
        b.ret(v);
        if detour {
            b.begin(back);
            // Not empty, so that it is not skipped over.
            let (t, one) = (b.get(Local(1)), b.konst(Ty::U64, 1));
            let t = b.bin(BinOp::Add, Ty::U64, t, one, false);
            b.set(Local(1), t);
            b.end(Term::Jump(entry));
        }
        b.begin(body);
        let (n, one) = (b.get(Local(0)), b.konst(Ty::U64, 1));
        let n = b.bin(BinOp::Sub, Ty::U64, n, one, true);
        b.set(Local(0), n);
        let t = b.get(Local(1));
        let t = b.call(CLOBBER1, vec![t], Ty::U64);
        let n = b.get(Local(0));
        let t = b.bin(BinOp::Xor, Ty::U64, t, n, false);
        b.set(Local(1), t);
        b.end(Term::Jump(if detour { back } else { entry }));
        check(&[b.finish()], &[(0, vec![0, 5]), (0, vec![1, 5]), (0, vec![9, 5])]);
    }
}

/// The block that returns early is also reached after the frame exists.
#[test]
fn shared_early_return() {
    let mut b = Builder::new(0, &[Ty::U64], Ty::U64);
    let (out, body, last) = (b.block(), b.block(), b.block());
    let (n, five) = (b.get(Local(0)), b.konst(Ty::U64, 5));
    let c = b.cmp(CmpOp::Lt, Ty::U64, n, five);
    b.branch(c, out, body);
    b.begin(out);
    let n = b.get(Local(0));
    let n = b.bin(BinOp::Add, Ty::U64, n, n, true);
    b.ret(n);
    b.begin(body);
    let n = b.get(Local(0));
    let v = b.call(CLOBBER1, vec![n], Ty::U64);
    b.set(Local(0), v);
    let (v, k) = (b.get(Local(0)), b.konst(Ty::U64, 40));
    let c = b.cmp(CmpOp::Lt, Ty::U64, v, k);
    b.branch(c, out, last);
    b.begin(last);
    let v = b.get(Local(0));
    b.ret(v);
    check(&[b.finish()], &[(0, vec![4]), (0, vec![5]), (0, vec![50])]);
}

/// The result of an early return is ready before the last use of the parameter
/// in the same register.
#[test]
fn early_return_reads_parameters_late() {
    let ty = Ty::F64;
    let mut b = Builder::new(0, &[ty, ty], ty);
    let (out, on) = (b.block(), b.block());
    let (x, y) = (b.get(Local(0)), b.get(Local(1)));
    let c = b.cmp(CmpOp::Lt, ty, x, y);
    b.branch(c, out, on);
    b.begin(out);
    let (x, y) = (b.get(Local(0)), b.get(Local(1)));
    let v = b.bin(BinOp::Mul, ty, x, y, false);
    let index = b.push(Inst::Cast { from: ty, to: Ty::Usize, a: x });
    let (len, pos) = (b.konst(Ty::Usize, 10), b.pos());
    b.push(Inst::Bounds { index, len, pos });
    b.ret(v);
    b.begin(on);
    let (x, y) = (b.get(Local(0)), b.get(Local(1)));
    let v = b.bin(BinOp::Rem, ty, x, y, false);
    b.ret(v);
    let bits = |x: f64, y: f64| (0, vec![x.to_bits(), y.to_bits()]);
    check(&[b.finish()], &[bits(3.0, 100.0), bits(20.0, 21.0), bits(9.5, 2.0), bits(f64::NAN, 1.0)]);
}

/// Blocks 1-5 form a loop, and block 6 jumps back into it, to 5.
#[test]
fn loops_that_overlap_without_nesting() {
    let mut b = Builder::new(0, &[Ty::U64, Ty::Bool], Ty::U64);
    let n = b.local(Ty::U64);
    let (header, exit, test, latch, far) = (b.block(), b.block(), b.block(), b.block(), b.block());
    let zero = b.konst(Ty::U64, 0);
    b.set(n, zero);
    b.end(Term::Jump(header));
    b.begin(header);
    let (v, three) = (b.get(n), b.konst(Ty::U64, 3));
    let c = b.cmp(CmpOp::Lt, Ty::U64, v, three);
    b.branch(c, test, exit);
    b.begin(exit);
    let v = b.get(Local(0));
    b.ret(v);
    b.begin(test);
    // The only use of this local: it has to survive all of `far`.
    let c = b.get(Local(1));
    b.branch(c, latch, far);
    b.begin(latch);
    let (v, one) = (b.get(n), b.konst(Ty::U64, 1));
    let v = b.bin(BinOp::Add, Ty::U64, v, one, true);
    b.set(n, v);
    b.end(Term::Jump(header));
    b.begin(far);
    for k in 0..12 {
        let l = b.local(Ty::U64);
        let c = b.konst(Ty::U64, k | 1);
        b.set(l, c);
        let x = b.get(Local(0));
        let x = b.call(CLOBBER1, vec![x], Ty::U64);
        let y = b.get(l);
        let x = b.bin(BinOp::Xor, Ty::U64, x, y, false);
        b.set(Local(0), x);
    }
    b.end(Term::Jump(latch));
    check(&[b.finish()], &[(0, vec![7, 0]), (0, vec![7, 1])]);
}

/// Locals that are read before they are set count as 0: one of each type, some
/// set on one way only, some in a loop with two ways in, few and very many of them.
#[test]
fn locals_that_are_not_set() {
    let mut funcs = vec![];
    let mut calls = vec![];
    for (sym, extra) in [0, 5, 40, 90].into_iter().enumerate() {
        for swap in [false, true] {
            let sym = (sym * 2 + swap as usize) as u32;
            let mut b = Builder::new(sym, &[Ty::U64, Ty::Bool, Ty::Bool], Ty::U64);
            let types: Vec<Ty> = TYPES.into_iter().chain([Ty::F64]).cycle().take(11 + extra).collect();
            let all: Vec<Local> = types.iter().map(|&ty| b.local(ty)).collect();
            let sum = b.local(Ty::U64);
            let (some, first, second, exit) = (b.block(), b.block(), b.block(), b.block());
            let add = |b: &mut Builder, l: Local, ty: Ty| {
                let v = b.get(l);
                let v = if ty == Ty::U64 { v } else { b.push(Inst::Cast { from: ty, to: Ty::U64, a: v }) };
                let (s, k) = (b.get(sum), b.konst(Ty::U64, 7));
                let s = b.bin(BinOp::Mul, Ty::U64, s, k, false);
                let s = b.bin(BinOp::Add, Ty::U64, s, v, false);
                b.set(sum, s);
            };
            let c = b.get(Local(1));
            // Into the loop at one block or the other.
            if swap { b.branch(c, some, second) } else { b.branch(c, second, some) }
            b.begin(some);
            for (&l, &ty) in all.iter().zip(&types).step_by(3) {
                let v = b.push(Inst::Const { ty, bits: if ty == Ty::F64 { 1f64.to_bits() } else { 1 } });
                b.set(l, v);
            }
            b.end(Term::Jump(first));
            b.begin(first);
            for (&l, &ty) in all.iter().zip(&types).step_by(2) { add(&mut b, l, ty) }
            let x = b.get(sum);
            let x = b.call(CLOBBER1, vec![x], Ty::U64);
            b.set(sum, x);
            b.end(Term::Jump(second));
            b.begin(second);
            for (&l, &ty) in all.iter().zip(&types).skip(1).step_by(2) { add(&mut b, l, ty) }
            let (n, one, zero) = (b.get(Local(0)), b.konst(Ty::U64, 1), b.konst(Ty::U64, 0));
            let more = b.cmp(CmpOp::Ne, Ty::U64, n, zero);
            let n = b.bin(BinOp::Sub, Ty::U64, n, one, false);
            b.set(Local(0), n);
            b.branch(more, first, exit);
            b.begin(exit);
            let v = b.get(sum);
            b.ret(v);
            funcs.push(b.finish());
            for n in 0..3 { for c in 0..2 { calls.push((sym, vec![n, c, 0])); } }
        }
    }
    check(&funcs, &calls);
}

#[test]
fn compiling_is_deterministic() {
    // Buffers are reused between functions; that must not show.
    let f = fib(0);
    let first = tovi_codegen::compile_fn(&f);
    for seed in 0..50 {
        common::random::program(seed).funcs.iter().for_each(|f| drop(tovi_codegen::compile_fn(f)));
        assert_eq!(tovi_codegen::compile_fn(&f), first);
    }
}

// ---------------------------------------------------------------- The real runtime

/// Runs `main` in a child process, with the real printf and panic routine.
fn in_child(test: &str, main: impl Fn(&mut Builder), env: &[(&str, &str)]) -> Output {
    if std::env::var("TOVI_CHILD").as_deref() == Ok(test) {
        let mut b = Builder::new(3, &[], Ty::Unit);
        main(&mut b);
        let image = Image::new(&[(SymId(3), tovi_codegen::compile_fn(&b.finish()))], true);
        println!("<<<");
        let code = image.start();
        unsafe extern "C" {
            fn exit(code: i32) -> !;
        }
        unsafe { exit(code) };
    }
    let mut out = Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture", "--test-threads=1"])
        .env("TOVI_CHILD", test)
        .envs(env.iter().copied())
        .output()
        .unwrap();
    // Skip what the test harness prints.
    let at = out.stdout.windows(4).position(|w| w == b"<<<\n").expect("child did not start");
    out.stdout.drain(..at + 4);
    out
}

#[test]
fn real_output() {
    let out = in_child("real_output", |b| {
        let texts = ["100% ✓ %d %s\n", "größe=", "\n", ""];
        let texts = texts.map(|t| b.str(t));
        b.push(Inst::PrintStr(texts[0]));
        let l = b.local(Ty::U64);
        let c = b.konst(Ty::U64, -1);
        b.set(l, c);
        b.push(Inst::PrintStr(texts[1]));
        for ty in [Ty::I32, Ty::U32, Ty::I64, Ty::U64, Ty::Usize] {
            let a = b.get(l);
            let a = b.push(Inst::Cast { from: Ty::U64, to: ty, a });
            b.push(Inst::PrintVal { ty, a });
            b.push(Inst::PrintStr(texts[2]));
        }
        for op in [CmpOp::Eq, CmpOp::Ne] {
            let (x, y) = (b.get(l), b.get(l));
            let a = b.cmp(op, Ty::U64, x, y);
            b.push(Inst::PrintVal { ty: Ty::Bool, a });
        }
        b.push(Inst::PrintStr(texts[3]));
        b.end(Term::Return(None));
    }, &[]);
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "100% ✓ %d %s\ngröße=-1\n4294967295\n-1\n18446744073709551615\n18446744073709551615\ntruefalse"
    );
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn real_panic_with_message() {
    let out = in_child("real_panic_with_message", |b| {
        let (before, msg) = (b.str("before"), b.str("assertion failed: x % 2 == %s"));
        b.push(Inst::PrintStr(before));
        b.end(Term::Panic { msg, pos: Pos { line: 70_000, col: 9 } });
    }, &[]);
    assert_eq!(out.status.code(), Some(101));
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "before");
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "panicked at dir/test file.tovi:73017:9:\nassertion failed: x % 2 == %s\n"
    );
}

#[test]
fn real_panic_with_computed_message() {
    // Several times what a pipe holds, with NUL and `%`.
    const LEN: u32 = 300_000;
    for len in [0, 3, LEN] {
        let out = in_child("real_panic_with_computed_message", |b| {
            let len = std::env::var("TOVI_LEN").unwrap().parse().unwrap();
            let slot = b.slot(LEN, 1);
            let addr = b.push(Inst::SlotAddr(slot));
            let (fill, all) = (b.konst(Ty::I32, b'%' as i64), b.konst(Ty::Usize, LEN as i64));
            b.push(Inst::CallC { f: CFn::Memset, args: vec![addr, fill, all] });
            let nul = b.konst(Ty::U8, 0);
            b.store(Ty::U8, addr, 1, nul);
            let before = b.str("before");
            b.push(Inst::PrintStr(before));
            let len = b.konst(Ty::Usize, len);
            b.push(Inst::PanicBytes { addr, len, pos: Pos { line: 70_000, col: 9 } });
            b.end(Term::Unreachable);
        }, &[("TOVI_LEN", &len.to_string())]);
        let mut message = vec![b'%'; LEN as usize];
        message[1] = 0;
        message.truncate(len as usize);
        assert_eq!(out.status.code(), Some(101));
        assert_eq!(out.stdout, b"before");
        assert!(out.stderr == [&b"panicked at dir/test file.tovi:73017:9:\n"[..], &message, b"\n"].concat(), "{len}");
    }
}

#[test]
fn real_exit() {
    let out = in_child("real_exit", |b| {
        let (first, second) = (b.str("out"), b.str("err\n"));
        b.push(Inst::PrintStr(first));
        let (fd, at, len) = (b.konst(Ty::I32, 2), b.push(Inst::StrAddr(second)), b.konst(Ty::Usize, 4));
        b.push(Inst::CallC { f: CFn::Write, args: vec![fd, at, len] });
        let code = b.konst(Ty::I32, 256 + 9);
        b.push(Inst::CallC { f: CFn::Exit, args: vec![code] });
        b.end(Term::Unreachable);
    }, &[]);
    assert_eq!((out.status.code(), &out.stdout[..], &out.stderr[..]), (Some(9), &b"out"[..], &b"err\n"[..]));
}

#[test]
fn real_bounds() {
    let out = in_child("real_bounds", |b| {
        let l = b.local(Ty::Usize);
        let (c, len) = (b.konst(Ty::Usize, -1), b.konst(Ty::Usize, 3_000_000_000));
        b.set(l, c);
        let index = b.get(l);
        b.push(Inst::Bounds { index, len, pos: Pos { line: 2, col: 5 } });
        b.end(Term::Return(None));
    }, &[]);
    assert_eq!(out.status.code(), Some(101));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "panicked at dir/test file.tovi:3019:5:\nindex out of bounds: the len is 3000000000 but the index is 18446744073709551615\n"
    );
}

/// Every way of printing keeps its place among the others, and C's own way of
/// writing decimals to a number of digits is Rust's.
#[test]
fn real_decimals() {
    let mut numbers: Vec<f64> = [0.5, 1.5, 2.5, 0.25, 0.35, 0.125, 0.375, 1e21, 1e-7, 123456.789, 5e-324, 9.995, 0.0]
        .into_iter()
        .chain([f64::NAN, -f64::NAN, f64::INFINITY, f64::MAX, 1.0 / 3.0])
        .flat_map(|x| [x, -x])
        .collect();
    let mut r = Rng(3);
    numbers.extend((0..60).map(|_| f64::from_bits(r.next())));
    numbers.extend((0..60).map(|_| r.below(1 << 20) as f64 / 1024.0));
    let digits = [0, 1, 2, 3, 17, 40, 1100];
    let out = in_child("real_decimals", |b| {
        let l = b.local(Ty::F64);
        let bytes = b.str("bytes 100% ✓\n");
        let space = b.str(" ");
        for &x in &numbers {
            let v = b.float(x);
            b.set(l, v);
            for digits in digits {
                let a = b.get(l);
                b.push(Inst::PrintFixed { a, digits });
                b.push(Inst::PrintStr(space));
            }
            let a = b.get(l);
            b.push(Inst::PrintVal { ty: Ty::F64, a });
            let (addr, len) = (b.push(Inst::StrAddr(bytes)), b.konst(Ty::Usize, 15));
            b.push(Inst::PrintBytes { addr, len });
        }
        b.end(Term::Return(None));
    }, &[]);
    let expected: String = numbers
        .iter()
        .map(|x| digits.map(|d| format!("{x:.*} ", d as usize)).concat() + &format!("{x}bytes 100% ✓\n"))
        .collect();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), expected);
    assert_eq!(out.status.code(), Some(0));
}

/// Running out of stack is a fault whatever the frames look like: small ones
/// that touch nothing, or bigger ones whose arrays are never used. Rust's own
/// handler tells whether it was in the guard page, which is only one page.
#[test]
fn real_stack_overflow() {
    for size in [64, 4000, 4096, 16368, 16384, 16400, 100_000, 20 << 20, u32::MAX] {
        // A frame this big, which the mode of the test names.
        if std::env::var("TOVI_CHILD").is_ok() && std::env::var("TOVI_SIZE") != Ok(size.to_string()) {
            continue;
        }
        unsafe { std::env::set_var("TOVI_SIZE", size.to_string()) };
        let out = in_child("real_stack_overflow", |b| {
            b.slot(size, 1);
            b.call(3, vec![], Ty::Unit);
            b.end(Term::Return(None));
        }, &[]);
        let message = String::from_utf8_lossy(&out.stderr);
        assert!(message.contains("has overflowed its stack"), "{size}: {:?} {message}", out.status);
    }
}

#[test]
fn real_overflow() {
    let out = in_child("real_overflow", |b| {
        let l = b.local(Ty::I32);
        let c = b.konst(Ty::I32, 7);
        b.set(l, c);
        let (x, y) = (b.get(l), b.konst(Ty::I32, i32::MAX as i64));
        let v = b.push(Inst::Bin { op: BinOp::Mul, ty: Ty::I32, a: x, b: y, trap: true, pos: Pos { line: 0, col: 1 } });
        b.push(Inst::PrintVal { ty: Ty::I32, a: v });
        b.end(Term::Return(None));
    }, &[]);
    assert_eq!(out.status.code(), Some(101));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "panicked at dir/test file.tovi:3017:1:\nattempt to multiply with overflow\n"
    );
}

#[test]
fn bit_operations() {
    let ops = [BitOp::LeadingZeros, BitOp::TrailingZeros, BitOp::CountOnes, BitOp::SwapBytes, BitOp::ReverseBits];
    for ty in INTS {
        if ty.is_signed() && ty.bits() < 32 { continue }
        for op in ops {
            let ret = match op {
                BitOp::LeadingZeros | BitOp::TrailingZeros | BitOp::CountOnes => Ty::U32,
                BitOp::SwapBytes | BitOp::ReverseBits => ty,
            };
            all_pairs([ty, Ty::U32], ret, |b, x, _| b.push(Inst::Bit { op, ty, a: x }));
        }
        for left in [false, true] {
            all_pairs([ty, Ty::U32], ty, |b, x, y| b.push(Inst::Rotate { left, ty, a: x, b: y }));
        }
        if ty.bits() >= 32 {
            all_pairs([ty, ty], ty, |b, x, y| b.push(Inst::MulHi { ty, a: x, b: y }));
        }
    }
    for ty in [Ty::F32, Ty::F64] {
        all_pairs([ty, ty], ty, |b, x, y| {
            let bits = if ty == Ty::F32 { (-1e-30f32).to_bits() as u64 } else { (-1e-300f64).to_bits() };
            let c = b.push(Inst::Const { ty, bits });
            b.push(Inst::Fma { ty, a: x, b: y, c })
        });
    }
}

#[test]
fn reused_emitter() {
    let t = Ty::U64;
    let mut a = Builder::new(0, &[t], t);
    let slot = a.slot(8, 8);
    let addr = a.push(Inst::SlotAddr(slot));
    let x = a.get(Local(0));
    a.store(t, addr, 0, x);
    let live: Vec<_> = (0..40).map(|_| a.load(t, addr, 0)).collect();
    let mut sum = a.call(CLOBBER1, vec![x], t);
    for v in live { sum = a.bin(BinOp::Add, t, sum, v, true); }
    a.ret(sum);
    a.f.tables.push(Table { bytes: vec![1; 8], ..Table::default() }.into());
    let mut b = Builder::new(1, &[t], t);
    let x = b.get(Local(0));
    b.ret(x);
    let mut c = Builder::new(2, &[], Ty::Unit);
    let msg = c.str("panic after spills");
    c.end(Term::Panic { msg, pos: Pos::default() });
    let (a, b, c) = (a.finish(), b.finish(), c.finish());
    for f in [&a, &b, &a, &c, &b, &c, &a] {
        // The generator cache is thread-local. A new thread always starts empty.
        let fresh = std::thread::scope(|s| s.spawn(|| tovi_codegen::compile_fn(f)).join().unwrap());
        assert_eq!(tovi_codegen::compile_fn(f), fresh);
    }
}

#[test]
fn f32_operations() {
    let f32_edges: Vec<u64> = [
        0.0f32, -0.0, 1.0, -1.0, 0.5, -0.5, 1.5, -1.5, 2.5, -2.5, 0.1, 0.3,
        127.0, 128.0, -128.0, -129.0, 255.0, 256.0, 32767.0, -32768.0, 65535.0,
        16777215.0, 16777216.0, 16777218.0, 2147483648.0, -2147483648.0,
        f32::MIN_POSITIVE, f32::from_bits(1), f32::MAX, -f32::MAX,
        f32::INFINITY, f32::NEG_INFINITY, f32::NAN,
    ].into_iter().map(|x| x.to_bits() as u64).collect();
    // Binary ops + Rem + Cmp
    let mut funcs = vec![];
    let mut calls = vec![];
    for op in [BinOp::Add, BinOp::Sub, BinOp::Mul, BinOp::Div, BinOp::Rem] {
        let sym = funcs.len() as u32;
        let mut b = Builder::new(sym, &[Ty::F32, Ty::F32], Ty::F32);
        let (x, y) = (b.get(Local(0)), b.get(Local(1)));
        let r = b.bin(op, Ty::F32, x, y, false);
        b.ret(r);
        funcs.push(b.finish());
        for &a in &f32_edges {
            for &c in &f32_edges[..12] { calls.push((sym, vec![a, c])); }
        }
    }
    for op in [CmpOp::Eq, CmpOp::Ne, CmpOp::Lt, CmpOp::Le, CmpOp::Gt, CmpOp::Ge] {
        let sym = funcs.len() as u32;
        let mut b = Builder::new(sym, &[Ty::F32, Ty::F32], Ty::Bool);
        let (x, y) = (b.get(Local(0)), b.get(Local(1)));
        let r = b.push(Inst::Cmp { op, ty: Ty::F32, a: x, b: y });
        b.ret(r);
        funcs.push(b.finish());
        for &a in &f32_edges[..16] {
            for &c in &f32_edges[..16] { calls.push((sym, vec![a, c])); }
        }
    }
    // Unary FloatOp + Neg
    for op in [FloatOp::Sqrt, FloatOp::Abs, FloatOp::Floor, FloatOp::Ceil, FloatOp::Trunc, FloatOp::Round] {
        let sym = funcs.len() as u32;
        let mut b = Builder::new(sym, &[Ty::F32], Ty::F32);
        let x = b.get(Local(0));
        let r = b.push(Inst::Float { op, ty: Ty::F32, a: x });
        b.ret(r);
        funcs.push(b.finish());
        for &a in &f32_edges { calls.push((sym, vec![a])); }
    }
    let sym = funcs.len() as u32;
    let mut b = Builder::new(sym, &[Ty::F32], Ty::F32);
    let (x, pos) = (b.get(Local(0)), b.pos());
    let r = b.push(Inst::Neg { ty: Ty::F32, a: x, trap: false, pos });
    b.ret(r);
    funcs.push(b.finish());
    for &a in &f32_edges { calls.push((sym, vec![a])); }
    // Casts f32 <-> f64 and f32 <-> all ints
    for to in INTS.into_iter().chain([Ty::F64, Ty::F32]) {
        let sym = funcs.len() as u32;
        let mut b = Builder::new(sym, &[Ty::F32], to);
        let x = b.get(Local(0));
        let r = b.push(Inst::Cast { from: Ty::F32, to, a: x });
        b.ret(r);
        funcs.push(b.finish());
        for &a in &f32_edges { calls.push((sym, vec![a])); }
    }
    for from in INTS.into_iter().chain([Ty::F64]) {
        let sym = funcs.len() as u32;
        let mut b = Builder::new(sym, &[from], Ty::F32);
        let x = b.get(Local(0));
        let r = b.push(Inst::Cast { from, to: Ty::F32, a: x });
        b.ret(r);
        funcs.push(b.finish());
        for v in edges(from) { calls.push((sym, vec![v])); }
    }
    // 8 f32 parameters in s0..s7 + memory load/store (4 bytes)
    let sym = funcs.len() as u32;
    let mut b = Builder::new(sym, &[Ty::F32; 8], Ty::F32);
    let slot = b.slot(32, 4);
    let addr = b.push(Inst::SlotAddr(slot));
    for k in 0..8u32 {
        let v = b.get(Local(k));
        b.store(Ty::F32, addr, (k * 4) as i32, v);
    }
    let mut acc = b.load(Ty::F32, addr, 0);
    for k in 1..8u32 {
        let v = b.load(Ty::F32, addr, (k * 4) as i32);
        acc = b.bin(BinOp::Add, Ty::F32, acc, v, false);
    }
    b.ret(acc);
    funcs.push(b.finish());
    calls.push((sym, [1.5f32, -2.25, 3.125, 0.5, 10.0, -4.0, 0.125, 100.0].map(|x| x.to_bits() as u64).to_vec()));
    check(&funcs, &calls);
}
