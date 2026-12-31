//! Every operation on edge values, folded pairs of operations, and
//! hand-written functions for conventions and limits.
#![cfg(target_arch = "aarch64")]
mod common;
use common::load::{CLOBBER1, CLOBBER8, CLOBBER_F, CLOBBER_MIX, Image, Ran};
use common::random::Rng;
use common::{BINS, Builder, CMPS, INTS, TYPES, check};
use tovi_ir::*;
use tovi_ssa::interp::mask;
use tovi_ssa::{Edge, Loc, Op, Term, Value};
use BinOp::*;

fn edges(ty: Ty) -> Vec<u64> {
    if ty == Ty::Bool { return vec![0, 1]; }
    if ty == Ty::F64 {
        let v = [
            0.0, 1.0, 0.5, 1.5, 2.5, 0.1, 3.0, 0.49999999999999994, 4503599627370497.5, 9007199254740993.0, 127.9, 128.0, 129.0, 255.5, 256.0, 32767.5, 32768.0,
            65535.9, 65536.0, 2147483647.0, 2147483648.0, 4294967295.9, 4294967296.0, 9223372036854774784.0, 9223372036854775808.0, 18446744073709549568.0,
            18446744073709551616.0, 1e300, f64::MAX, f64::MIN_POSITIVE, 5e-324, f64::INFINITY, f64::NAN, 1.0 / 3.0,
        ];
        return v.iter().flat_map(|v| [v.to_bits(), (-v).to_bits()]).collect();
    }
    let min = 1u64 << (ty.bits() - 1);
    let mut v = vec![0, 1, 2, 3, 7, 8, 10, 31, 32, 33, 63, 64, 100, 4095, 4096, 4097, 0xFFF000, 46340, 46341, 65535, 65536];
    v.extend([min, min + 1, min - 1, min - 2, min >> 1, !0, !0 - 1, !0 - 2, !0 - 7, !0 - 4095, !0 - 4096]);
    v.extend([0x5555_5555_5555_5555, 0x1234_5678_9ABC_DEF0, 3_037_000_500, 1 << 32, (1 << 32) - 1]);
    v.iter_mut().for_each(|v| *v = mask(ty, *v));
    v.sort();
    v.dedup();
    v
}

/// Compiles `op` on parameters, and with each constant on either side, and
/// runs all pairs of edge values. `op` may refuse a pair of constants.
fn all_pairs(tys: [Ty; 2], ret: Ty, ok: impl Fn(u64, u64) -> bool, op: impl Fn(&mut Builder, Value, Value) -> Value) {
    let (left, right) = (edges(tys[0]), edges(tys[1]));
    let mut funcs = vec![];
    let mut calls = vec![];
    let mut add = |consts: [Option<u64>; 2]| {
        let sym = funcs.len() as u32;
        let (mut b, p) = Builder::new(sym, &tys, ret);
        let x = consts[0].map_or(p[0], |c| b.push(Op::Const(c), tys[0]));
        let y = consts[1].map_or(p[1], |c| b.push(Op::Const(c), tys[1]));
        let v = op(&mut b, x, y);
        b.ret(v);
        funcs.push(b.f);
        for &a in &left {
            for &b in &right {
                if consts[0].is_none_or(|c| c == a) && consts[1].is_none_or(|c| c == b) && ok(a, b) { calls.push((sym, vec![a, b])); }
            }
        }
    };
    add([None, None]);
    for &c in &right { add([None, Some(c)]); }
    for &c in &left { add([Some(c), None]); }
    for (i, &c) in left.iter().enumerate() { add([Some(c), Some(right[i * 7 % right.len()])]); }
    check(&funcs, &calls);
}

#[test]
fn every_binary_operation() {
    for ty in INTS {
        for op in BINS {
            let right = if matches!(op, Shl | Shr) { Ty::U64 } else { ty };
            for trap in [true, false] { all_pairs([ty, right], ty, |_, _| true, |b, x, y| b.bin(op, x, y, trap)); }
        }
        let fine = |a: u64, b: u64| b != 0 && !(ty.is_signed() && b == mask(ty, !0) && a == 1 << (ty.bits() - 1));
        all_pairs([ty, ty], ty, fine, |b, x, y| b.push(Op::DivUnchecked { a: x, b: y }, ty));
        all_pairs([ty, ty], ty, fine, |b, x, y| b.push(Op::RemUnchecked { a: x, b: y }, ty));
        if ty.bits() < 32 { continue; }
        all_pairs([ty, ty], ty, |_, _| true, |b, x, y| b.push(Op::MulHi { a: x, b: y }, ty));
        for by in [1, 3, 31] {
            all_pairs([ty, ty], ty, |_, _| true, |b, x, y| { let h = b.push(Op::MulHi { a: x, b: y }, ty); b.bini(Shr, h, by, false) });
        }
    }
    for op in [And, Or, Xor] { all_pairs([Ty::Bool; 2], Ty::Bool, |_, _| true, |b, x, y| b.bin(op, x, y, false)); }
    for ty in [Ty::F32, Ty::F64] {
        let c_bits = if ty == Ty::F32 { (-1e-30f32).to_bits() as u64 } else { (-1e-300f64).to_bits() };
        all_pairs([ty, ty], ty, |_, _| true, |b, x, y| { let c = b.push(Op::Const(c_bits), ty); b.push(Op::Fma { a: x, b: y, c }, ty) });
        // Force all three FMA operands to be spilled across 32 live floats so D31/D30/D29 fetch is exercised.
        let (mut b, ps) = Builder::new(0, &[ty, ty, ty], ty);
        let (x, y, z) = (ps[0], ps[1], ps[2]);
        let mut live = vec![];
        for i in 0..32u32 {
            let bits = if ty == Ty::F32 { (i as f32 + 1.5).to_bits() as u64 } else { (i as f64 + 1.5).to_bits() };
            let k = b.push(Op::Const(bits), ty);
            live.push(b.bin(Add, x, k, false));
        }
        let mut acc = b.push(Op::Fma { a: x, b: y, c: z }, ty);
        for v in live { acc = b.push(Op::Fma { a: acc, b: y, c: v }, ty); }
        b.ret(acc);
        let a_bits = if ty == Ty::F32 { 1.5f32.to_bits() as u64 } else { 1.5f64.to_bits() };
        let b_bits = if ty == Ty::F32 { 1065353217 } else { 4607182418800017409 };
        check(&[b.f], &[(0, vec![a_bits, b_bits, c_bits])]);
    }
}

#[test]
fn every_unary_operation() {
    for from in TYPES {
        for to in TYPES {
            if to == Ty::Bool && from != Ty::Bool { continue; }
            // Alone, and used by 64-bit and 32-bit operations.
            all_pairs([from, to], to, |_, _| true, |b, x, _| b.cast(x, to));
            all_pairs([from, to], to, |_, _| true, |b, x, y| { let x = b.cast(x, to); b.bin(Xor, x, y, false) });
            for last in INTS {
                if to == Ty::Bool { continue; }
                all_pairs([from, to], last, |_, _| true, |b, x, y| { let x = b.cast(x, to); let v = b.bin(Add, x, y, false); b.cast(v, last) });
                all_pairs([from, last], last, |_, _| true, |b, x, y| { let x = b.cast(x, to); let v = b.cast(x, last); b.bin(Sub, y, v, false) });
            }
        }
        all_pairs([from, from], from, |_, _| true, |b, x, _| b.push(Op::Not(x), from));
        if from.is_signed() {
            for trap in [false, true] {
                all_pairs([from, from], from, |_, _| true, |b, x, _| { let loc = b.loc(); b.push(Op::Neg { a: x, trap, loc }, from) });
            }
        }
    }
}

/// The bits of a decimal as a number and back: alone, computed with, and of what was just computed.
#[test]
fn bits_of_decimals() {
    for (float, ints) in [(Ty::F64, &[Ty::I64, Ty::U64, Ty::Usize][..]), (Ty::F32, &[Ty::I32, Ty::U32])] {
        for &int in ints {
            let bits = |b: &mut Builder, a, ty| b.push(Op::Bits(a), ty);
            all_pairs([int, int], float, |_, _| true, |b, x, _| bits(b, x, float));
            all_pairs([int, int], int, |_, _| true, |b, x, y| { let x = bits(b, x, float); let x = bits(b, x, int); b.bin(Xor, x, y, false) });
            all_pairs([int, int], float, |_, _| true, |b, x, y| { let x = b.bin(Xor, x, y, false); bits(b, x, float) });
            all_pairs([int, int], Ty::Bool, |_, _| true, |b, x, y| { let (x, y) = (bits(b, x, float), bits(b, y, float)); b.push(Op::Cmp { op: CmpOp::Lt, a: x, b: y }, Ty::Bool) });
            all_pairs([float, int], int, |_, _| true, |b, x, _| bits(b, x, int));
            all_pairs([float, int], int, |_, _| true, |b, x, y| { let x = bits(b, x, int); b.bin(Add, x, y, false) });
            all_pairs([float, int], Ty::U8, |_, _| true, |b, x, _| { let x = bits(b, x, int); let x = b.bini(Shr, x, int.bits() as i64 - 8, false); b.cast(x, Ty::U8) });
        }
    }
}

/// F64 against both the interpreter, which follows Rust, and all edge values.
#[test]
fn float_operations() {
    let t = Ty::F64;
    for op in [Add, Sub, Mul, Div, Rem] { all_pairs([t, t], t, |_, _| true, |b, x, y| b.bin(op, x, y, false)); }
    for op in [FloatOp::Sqrt, FloatOp::Abs, FloatOp::Floor, FloatOp::Ceil, FloatOp::Trunc, FloatOp::Round] {
        all_pairs([t, t], t, |_, _| true, |b, x, _| b.push(Op::Float { op, a: x }, t));
        for to in INTS { all_pairs([t, t], to, |_, _| true, |b, x, _| { let v = b.push(Op::Float { op, a: x }, t); b.cast(v, to) }); }
    }
    let neg = |b: &mut Builder, a| { let loc = b.loc(); b.push(Op::Neg { a, trap: false, loc }, Ty::F64) };
    all_pairs([t, t], t, |_, _| true, |b, x, _| neg(b, x));
    all_pairs([t, t], t, |_, _| true, |b, x, y| { let v = b.bin(Mul, x, y, false); neg(b, v) });
    all_pairs([t, t], t, |_, _| true, |b, x, y| { let v = b.bin(Sub, x, y, false); b.push(Op::Float { op: FloatOp::Abs, a: v }, t) });
    // Rounded twice, never fused.
    for op in [Add, Sub] {
        all_pairs([t, t], t, |_, _| true, |b, x, y| { let v = b.bin(Mul, x, y, false); b.bin(op, v, y, false) });
        all_pairs([t, t], t, |_, _| true, |b, x, y| { let v = b.bin(Mul, x, y, false); b.bin(op, x, v, false) });
    }
    for ty in INTS {
        all_pairs([t, t], ty, |_, _| true, |b, x, _| b.cast(x, ty));
        all_pairs([ty, ty], t, |_, _| true, |b, x, _| b.cast(x, t));
        // Through another integer type, before and after.
        for via in INTS {
            all_pairs([ty, ty], t, |_, _| true, |b, x, _| { let x = b.cast(x, via); b.cast(x, t) });
            all_pairs([t, t], ty, |_, _| true, |b, x, _| { let x = b.cast(x, via); b.cast(x, ty) });
        }
    }
    for f in [CFn::Pow, CFn::Atan2] { all_pairs([t, t], t, |_, _| true, |b, x, y| b.call_c(f, &[x, y])); }
    for f in [CFn::Sin, CFn::Cos, CFn::Tan, CFn::Exp, CFn::Ln, CFn::Log2, CFn::Log10] { all_pairs([t, t], t, |_, _| true, |b, x, _| b.call_c(f, &[x])); }
}

/// Every comparison, inverted or not, on NaN and all other values.
#[test]
fn float_conditions() { check_float_conditions(&CMPS) }

#[test]
#[ignore = "subset for quick.sh"]
fn quick_float_conditions() { check_float_conditions(&[CmpOp::Lt, CmpOp::Le]) }

fn check_float_conditions(ops: &[CmpOp]) {
    let t = Ty::F64;
    let either = |b: &mut Builder, c, x, y| {
        let ((s, _), (t, _)) = (b.block(&[], 0), b.block(&[], 0));
        b.branch(c, (s, &[]), (t, &[]));
        b.at(s);
        b.ret(x);
        b.at(t);
        y
    };
    for &op in ops {
        for neg in [false, true] {
            let cmp = |b: &mut Builder, x, y| { let c = b.cmp(op, x, y); if neg { b.push(Op::Not(c), Ty::Bool) } else { c } };
            all_pairs([t, t], Ty::Bool, |_, _| true, |b, x, y| cmp(b, x, y));
            all_pairs([t, t], t, |_, _| true, |b, x, y| { let c = cmp(b, x, y); b.select(c, x, y) });
            all_pairs([t, t], Ty::I32, |_, _| true, |b, x, y| { let c = cmp(b, x, y); let (p, q) = (b.konst(Ty::I32, 7), b.konst(Ty::I32, 8)); b.select(c, p, q) });
            all_pairs([t, t], Ty::I64, |_, _| true, |b, x, y| { let c = cmp(b, x, y); let (p, q) = (b.konst(Ty::I64, 5), b.konst(Ty::I64, 9)); either(b, c, p, q) });
            for &second in ops {
                for join in [And, Or] {
                    // With a second comparison, of F64 or integers.
                    all_pairs([t, t], Ty::I64, |_, _| true, |b, x, y| {
                        let c = cmp(b, x, y);
                        let k = b.float(1.5);
                        let d = b.cmp(second, y, k);
                        let e = b.bin(join, c, d, false);
                        let (p, q) = (b.konst(Ty::I64, 5), b.konst(Ty::I64, 9));
                        either(b, e, p, q)
                    });
                    all_pairs([t, Ty::I32], Ty::Bool, |_, _| true, |b, x, y| {
                        let (c, d, k) = (b.cmpi(second, y, 4), b.float(0.0), b.float(-3.0));
                        let e = cmp(b, x, d);
                        let v = b.bin(join, c, e, false);
                        let w = cmp(b, k, x);
                        b.bin(if join == And { Or } else { And }, v, w, false)
                    });
                }
            }
        }
    }
}

/// Comparisons as values, in branches and selects, alone and combined.
#[test]
fn conditions() { check_conditions(&TYPES, &CMPS) }

#[test]
#[ignore = "subset for quick.sh"]
fn quick_conditions() { check_conditions(&[Ty::U32], &[CmpOp::Lt, CmpOp::Le]) }

fn check_conditions(types: &[Ty], ops: &[CmpOp]) {
    for &ty in types {
        for &op in ops {
            all_pairs([ty, ty], Ty::Bool, |_, _| true, |b, x, y| b.cmp(op, x, y));
            all_pairs([ty, ty], ty, |_, _| true, |b, x, y| { let c = b.cmp(op, x, y); b.select(c, y, x) });
            for neg in [false, true] {
                all_pairs([ty, ty], ty, |_, _| true, |b, x, y| {
                    let mut c = b.cmp(op, x, y);
                    if neg { c = b.push(Op::Not(c), Ty::Bool); }
                    let ((s, _), (t, _)) = (b.block(&[], 0), b.block(&[], 0));
                    b.branch(c, (s, &[]), (t, &[]));
                    b.at(s);
                    b.ret(x);
                    b.at(t);
                    y
                });
            }
        }
    }
    // Two comparisons joined, used by a branch, a select and as a value.
    for ty in [Ty::I32, Ty::U64] {
        for (i, op) in ops.iter().copied().enumerate() {
            for (j, second) in ops.iter().copied().enumerate() {
                for shape in 0..6 {
                    let join = if (i + j + shape) % 2 == 0 { And } else { Or };
                    all_pairs([ty, ty], ty, |_, _| true, |b, x, y| {
                        let c = b.cmp(op, x, y);
                        let mut d = b.cmpi(second, y, [0, 5, -7, 100][(i + shape) % 4]);
                        if shape == 3 { d = b.push(Op::Not(d), Ty::Bool); }
                        let mut e = b.bin(join, c, d, false);
                        if shape == 4 { let z = b.cmpi(second, x, 3); e = b.bin(if join == And { Or } else { And }, z, e, false); }
                        if shape == 5 {
                            let t = b.konst(Ty::Bool, (join == Or) as i64);
                            e = if join == Or { b.select(c, t, d) } else { b.select(c, d, t) };
                        }
                        match shape {
                            0 => b.cast(e, ty),
                            1 => b.select(e, x, y),
                            _ => {
                                let ((s, _), (t, _)) = (b.block(&[], 0), b.block(&[], 0));
                                b.branch(e, (s, &[]), (t, &[]));
                                b.at(s);
                                b.ret(x);
                                b.at(t);
                                y
                            }
                        }
                    });
                }
            }
        }
    }
}

/// Tests of a bit, of a mask and of zero.
#[test]
fn tests_against_zero() {
    for ty in INTS {
        for op in CMPS {
            for m in [1i64, 0x80, 6, 5, -16, 1 << (ty.bits() - 1)] {
                for shift in [0, 3] {
                    all_pairs([ty, ty], ty, |_, _| true, |b, x, y| {
                        let s = if shift == 0 { x } else { b.bini(Shr, x, shift, false) };
                        let v = b.bini(And, s, m, false);
                        let c = b.cmpi(op, v, 0);
                        let ((s, _), (t, _)) = (b.block(&[], 0), b.block(&[], 0));
                        b.branch(c, (s, &[]), (t, &[]));
                        b.at(s);
                        b.ret(y);
                        b.at(t);
                        b.select(c, y, x)
                    });
                }
            }
        }
    }
}

/// Two operations in a row, where the second can absorb the first.
#[test]
fn folded_operations() {
    for ty in INTS {
        let bits = ty.bits() as i64;
        for op in [Add, Sub, And, Or, Xor] {
            for trap in [false, true] {
                for swap in [false, true] {
                    let bin = |b: &mut Builder, x, v| if swap { b.bin(op, x, v, trap) } else { b.bin(op, v, x, trap) };
                    all_pairs([ty, ty], ty, |_, _| true, |b, x, y| { let v = b.bin(Mul, x, y, false); bin(b, x, v) });
                    for (shift, by) in [(Shl, 1), (Shl, 3), (Shr, 5), (Shl, bits - 1), (Shr, bits - 1)] {
                        all_pairs([ty, ty], ty, |_, _| true, |b, x, y| { let v = b.bini(shift, y, by, true); bin(b, x, v) });
                    }
                    // Rotation, alone and as an operand.
                    all_pairs([ty, ty], ty, |_, _| true, |b, x, y| {
                        let (l, r) = (b.bini(Shl, y, 7, false), b.bini(Shr, y, bits - 7, false));
                        let v = b.bin(Or, l, r, false);
                        bin(b, x, v)
                    });
                    all_pairs([ty, ty], ty, |_, _| true, |b, x, y| { let v = b.push(Op::Not(y), ty); bin(b, x, v) });
                }
            }
            all_pairs([ty, ty], ty, |_, _| true, |b, x, y| { let (l, r) = (b.bini(Shl, x, 9, false), b.bini(Shr, y, bits - 9, false)); b.bin(op, l, r, false) });
        }
        // Conditional increments and the like.
        for shape in 0..8 {
            all_pairs([ty, ty], ty, |_, _| true, |b, x, y| {
                let c = b.cmp(CmpOp::Lt, x, y);
                match shape {
                    0 => { let v = b.cast(c, ty); b.bin(Add, x, v, false) }
                    1 => { let v = b.bini(Add, y, 1, false); b.select(c, x, v) }
                    2 => { let v = b.push(Op::Not(y), ty); b.select(c, v, x) }
                    3 => { let (v, w) = (b.konst(ty, 7), b.konst(ty, 8)); b.select(c, v, w) }
                    4 => { let (v, w) = (b.konst(ty, 0), b.konst(ty, -1)); b.select(c, v, w) }
                    5 => { let (v, w) = (b.konst(ty, 1), b.konst(ty, 0)); b.select(c, v, w) }
                    6 => { let (v, w) = (b.konst(ty, -5), b.konst(ty, 5)); b.select(c, v, w) }
                    _ => { let (v, w) = (b.konst(ty, 6), b.konst(ty, -7)); b.select(c, w, v) }
                }
            });
        }
        // Bit fields.
        for (first, a, second, c) in [
            (Shr, 3, And, 15), (Shr, bits - 4, And, 255), (Shl, 3, And, 0xF8), (Shl, 3, And, 0xFF), (And, 63, Shl, 4), (And, 0xFFFF, Shl, bits - 8),
            (Shl, 5, Shr, 9), (Shl, 9, Shr, 5), (Shl, bits - 8, Shr, bits - 8), (Shr, 4, Shl, 4), (Shr, 9, Shl, 3), (Shr, 3, Shl, 9),
        ] {
            all_pairs([ty, ty], ty, |_, _| true, |b, x, _| { let v = b.bini(first, x, a, false); b.bini(second, v, c, false) });
        }
        for from in [Ty::I32, Ty::U32, Ty::Bool] {
            for by in [1, 4, 5, 20] {
                for shift in [Shl, Shr] {
                    all_pairs([from, ty], ty, |_, _| true, |b, x, y| { let v = b.cast(x, ty); let v = b.bini(shift, v, by, false); b.bin(Add, y, v, false) });
                    all_pairs([from, ty], ty, |_, _| true, |b, x, _| { let v = b.cast(x, ty); b.bini(shift, v, by, false) });
                    if from != Ty::Bool { all_pairs([from, ty], ty, |_, _| true, |b, x, _| { let v = b.bini(shift, x, by, false); b.cast(v, ty) }); }
                }
            }
            all_pairs([from, from], ty, |_, _| true, |b, x, y| { let (x, y) = (b.cast(x, ty), b.cast(y, ty)); b.bin(Mul, x, y, false) });
        }
        // Variable shifts whose amount needs no work.
        for shift in [Shl, Shr] {
            all_pairs([ty, ty], ty, |_, _| true, |b, x, y| { let m = b.bini(And, y, bits - 1, false); let m = b.cast(m, Ty::U64); b.bin(shift, x, m, false) });
            all_pairs([ty, ty], ty, |_, _| true, |b, x, y| { let k = b.konst(ty, bits); let m = b.bin(Sub, k, y, false); let m = b.cast(m, Ty::U64); b.bin(shift, x, m, false) });
            all_pairs([ty, ty], ty, |_, _| true, |b, x, y| { let m = b.cast(y, Ty::U64); b.bin(shift, x, m, true) });
        }
    }
}

#[test]
fn arguments_and_results() {
    // Eight arguments reversed, passed on, and mixed with constants.
    let u = Ty::U64;
    let (mut b, p) = Builder::new(0, &[u; 8], u);
    let rev: Vec<Value> = p.iter().rev().copied().collect();
    let r = b.call(CLOBBER8, &rev, u);
    let k = b.konst(u, 77);
    let s = b.call(CLOBBER8, &[p[1], p[0], k, p[3], p[2], r, p[5], p[5]], u);
    let t = b.call(CLOBBER1, &[p[7]], u);
    let v = b.bin(Xor, s, t, false);
    let v = b.bin(Xor, v, r, false);
    b.ret(v);
    check(&[b.f], &[(0, vec![1, 2, 3, 4, 5, 6, 7, 8]), (0, vec![!0, 0, 9, 1 << 63, 5, 5, 5, 11])]);
}

#[test]
fn printing() {
    let tys = [Ty::I32, Ty::U32, Ty::I64, Ty::U64, Ty::Usize, Ty::Bool, Ty::Bool, Ty::I64];
    let (mut b, p) = Builder::new(0, &tys, Ty::Unit);
    let pct = b.str("100% %d ");
    let nl = b.str("\n");
    // More values than fit in one call, with constants between them.
    for round in 0..3 {
        b.push(Op::PrintStr(pct), Ty::Unit);
        for &v in &p { b.push(Op::PrintVal(v), Ty::Unit); b.push(Op::PrintStr(nl), Ty::Unit); }
        let k = b.konst(Ty::I32, -5 + round);
        b.push(Op::PrintVal(k), Ty::Unit);
    }
    b.end(Term::Return(None));
    let mut calls = vec![(0, vec![0; 8]), (0, vec![1; 8])];
    calls.push((0, vec![0xFFFF_FFFF, 0xFFFF_FFFF, !0, !0, !0, 1, 0, 1 << 63]));
    check(&[b.f], &calls);
}

/// Parameters that trade places around a loop.
#[test]
fn swaps() {
    let u = Ty::U64;
    for n in 2..9usize {
        for turn in 1..n {
            let (mut b, p) = Builder::new(0, &vec![u; n - 1], u);
            let zero = b.konst(u, 0);
            let mut init = p.clone();
            init.push(zero);
            let (head, h) = b.block(&vec![u; n + 1], 1);
            let (exit, _) = b.block(&[], 0);
            b.jump(head, &[&init[..], &[zero]].concat());
            b.at(head);
            let i = b.bini(Add, h[n], 1, false);
            let c = b.cmpi(CmpOp::Lt, i, 7);
            let next: Vec<Value> = (0..n).map(|k| h[(k + turn) % n]).chain([i]).collect();
            b.branch(c, (head, &next), (exit, &[]));
            b.at(exit);
            let mut s = h[0];
            for &x in &h[1..n] { s = b.bini(Mul, s, 31, false); s = b.bin(Add, s, x, false); }
            b.ret(s);
            check(&[b.f], &[(0, (1..n as u64).collect())]);
        }
    }
}

/// More live values than registers, with and without calls between them.
#[test]
fn high_pressure() {
    let u = Ty::U64;
    for n in [20, 27, 40, 100] {
        for calls in [0, 1, 3] {
            let (mut b, p) = Builder::new(0, &[u, u], u);
            let vals: Vec<Value> = (0..n).map(|k| { let t = b.bini(Mul, p[0], k * k + 11, false); b.bin(Xor, t, p[1], false) }).collect();
            let zero = b.konst(u, 0);
            let (head, h) = b.block(&[u, u], 1);
            let (exit, _) = b.block(&[], 0);
            b.jump(head, &[zero, zero]);
            b.at(head);
            let mut s = h[1];
            for (k, &v) in vals.iter().enumerate() {
                s = b.bin([Add, Xor, Sub][k % 3], s, v, false);
                if calls != 0 && k % (vals.len() / calls + 1) == 7 { s = b.call(CLOBBER1, &[s], u); }
            }
            let i = b.bini(Add, h[0], 1, false);
            let c = b.cmpi(CmpOp::Lt, i, 5);
            b.branch(c, (head, &[i, s]), (exit, &[]));
            b.at(exit);
            for &v in &vals { s = b.bini(Mul, s, 3, false); s = b.bin(Add, s, v, false); }
            b.ret(s);
            check(&[b.f], &[(0, vec![3, 5]), (0, vec![!0, 1 << 40])]);
        }
    }
}

/// All three operands of a multiply-add in memory, and stack offsets beyond
/// the reach of a load.
#[test]
fn many_slots() {
    let u = Ty::U64;
    for n in [60usize, 5000] {
        let (mut b, p) = Builder::new(0, &[u], u);
        let mut vals = vec![p[0]];
        for k in 0..n { let v = b.bini(Add, vals[k], k as i64 * 3 + 1, false); vals.push(b.bini(Xor, v, 0x55, false)); }
        let mut s = b.call(CLOBBER1, &[p[0]], u);
        for k in 0..n {
            let m = b.bin(Mul, vals[k], vals[(k * 7 + 5) % n], false);
            let t = b.bin(if k % 2 == 0 { Add } else { Sub }, vals[(k * 13 + 1) % n], m, false);
            s = b.bin(Xor, s, t, false);
            s = b.bini(Mul, s, 5, false);
        }
        b.ret(s);
        check(&[b.f], &[(0, vec![3]), (0, vec![!0])]);
    }
}

/// Branches whose targets are out of reach of tbz and b.cond.
#[test]
fn far_branches() {
    let t = Ty::I64;
    for n in [3000, 100_000] {
        let (mut b, p) = Builder::new(0, &[t], t);
        let c = b.cmpi(CmpOp::Lt, p[0], 0);
        let (long, _) = b.block(&[], 0);
        let (end, e) = b.block(&[t], 0);
        b.branch(c, (end, &[p[0]]), (long, &[]));
        b.at(long);
        let mut v = p[0];
        for k in 0..n { v = b.bini([Mul, Add, Xor][k % 3], v, 0x1234_5679 + k as i64, false); if k % 1000 == 5 { v = b.bini(Add, v, 1, true); } }
        b.jump(end, &[v]);
        b.at(end);
        let w = b.bini(Mul, e[0], 7, false);
        b.ret(w);
        check(&[b.f], &[(0, vec![3]), (0, vec![!0])]);
    }
}

/// Panics report the function they were written in.
#[test]
fn panics() {
    let t = Ty::I32;
    let mut funcs = vec![];
    let mut calls = vec![];
    for sym in 0..3u32 {
        let (mut b, p) = Builder::new(sym, &[t, t], t);
        let loc = |s: u32, line| Loc { func: SymId(s), pos: Pos { line, col: 70_000 + s } };
        let x = b.push(Op::Bin { op: Add, a: p[0], b: p[1], trap: true, loc: loc(1, 3) }, t);
        let y = b.push(Op::Bin { op: Mul, a: x, b: p[1], trap: true, loc: loc(2, 100_000) }, t);
        let z = b.push(Op::Bin { op: Div, a: y, b: p[0], trap: true, loc: loc(sym, 0) }, t);
        let c = b.cmpi(CmpOp::Eq, z, 6);
        let ((bad, _), (good, _)) = (b.block(&[], 0), b.block(&[], 0));
        b.branch(c, (bad, &[]), (good, &[]));
        b.at(bad);
        let msg = b.str("a \"message\" with 100%");
        b.end(Term::Panic { msg, loc: loc(2, 9) });
        b.at(good);
        b.ret(z);
        funcs.push(b.f);
        for args in [[1, 2], [0x7FFF_FFFF, 1], [100_000, 100_000], [0, 5], [2, 2], [0xFFFF_FFFF, 0]] { calls.push((sym, args.to_vec())); }
    }
    check(&funcs, &calls);
}

/// The numbers of functions differ from build to build; the code does not.
#[test]
fn panics_do_not_go_by_the_number_of_their_function() {
    let code = |one: u32, two: u32| {
        let t = Ty::I32;
        let (mut b, p) = Builder::new(0, &[t, t], t);
        let loc = |s: u32, line| Loc { func: SymId(s), pos: Pos { line, col: 7 } };
        let mut v = p[0];
        for (k, s) in [one, two, one, 0, two].into_iter().enumerate() { v = b.push(Op::Bin { op: Add, a: v, b: p[1], trap: true, loc: loc(s, k as u32 + 1) }, t); }
        b.ret(v);
        common::compile(&b.f).code
    };
    assert!(code(5, 9) == code(9, 5));
}

/// Functions from the first tier call optimized ones and the reverse.
#[test]
fn both_tiers_together() {
    // Tier 1: one(a, b) = two(b, a as i32) as u32 + a
    let one = IrFn {
        sym: SymId(0), locals: vec![Ty::I64, Ty::I32], param_count: 2, ret: Ty::U32,
        insts: vec![
            Inst::Get(tovi_ir::Local(0)), Inst::Get(tovi_ir::Local(1)), Inst::Cast { from: Ty::I64, to: Ty::I32, a: tovi_ir::Value(0) },
            Inst::Call { caller: Default::default(), callee: SymId(1), args: vec![tovi_ir::Value(1), tovi_ir::Value(2)].into(), ret: Ty::I32 },
            Inst::Cast { from: Ty::I32, to: Ty::U32, a: tovi_ir::Value(3) },
        ],
        blocks: vec![tovi_ir::Block { start: 0, end: 5, term: tovi_ir::Term::Return(Some(tovi_ir::Value(4))), loop_depth: 0 }],
        slots: vec![], promises: vec![], mixes: false, strs: vec![], tables: vec![],
    };
    // Tier 2: two(x, y) = three(x - y) ^ x, all i32
    let (mut b, p) = Builder::new(1, &[Ty::I32, Ty::I32], Ty::I32);
    let d = b.bin(Sub, p[0], p[1], false);
    let wide = b.cast(d, Ty::I64);
    let r = b.call(2, &[wide, d], Ty::I32);
    let v = b.bin(Xor, r, p[0], false);
    b.ret(v);
    // Tier 1: three(w, n) = (w as i32) * n
    let three = IrFn {
        sym: SymId(2), locals: vec![Ty::I64, Ty::I32], param_count: 2, ret: Ty::I32,
        insts: vec![
            Inst::Get(tovi_ir::Local(0)), Inst::Cast { from: Ty::I64, to: Ty::I32, a: tovi_ir::Value(0) }, Inst::Get(tovi_ir::Local(1)),
            Inst::Bin { op: Mul, ty: Ty::I32, a: tovi_ir::Value(1), b: tovi_ir::Value(2), trap: false, pos: Pos::default() },
        ],
        blocks: vec![tovi_ir::Block { start: 0, end: 4, term: tovi_ir::Term::Return(Some(tovi_ir::Value(3))), loop_depth: 0 }],
        slots: vec![], promises: vec![], mixes: false, strs: vec![], tables: vec![],
    };
    let image = Image::new(&[(SymId(0), tovi_codegen::compile_fn(&one)), (SymId(1), common::compile(&b.f)), (SymId(2), tovi_codegen::compile_fn(&three))], false);
    let mut r = Rng(5);
    for _ in 0..1000 {
        let (a, x) = (r.next(), r.next());
        let d = (x as i32).wrapping_sub(a as i32);
        let want = (d.wrapping_mul(d) ^ x as i32) as u32;
        assert_eq!(image.run(SymId(0), &[a, x]).0, Ran::Value(want as u64));
    }
}

/// Values stay in registers they arrived in on a path that returns early,
/// and only the rest of the function pays for a frame.
#[test]
fn early_exit_has_no_frame() {
    let k = common::kernels::all().into_iter().find(|k| k.name == "fib").unwrap();
    let code = common::compile(&k.funcs[0]).code;
    let code = code.arm64();
    let ret = code.iter().position(|&w| w == tovi_codegen::enc::RET).unwrap();
    assert!(code[..ret.min(3)].iter().all(|w| w & 0xFFC0_0000 != 0xA980_0000), "{}", common::disassemble(&common::compile(&k.funcs[0])));
}

#[test]
fn kernels_agree() {
    for k in common::kernels::all() { check(&k.funcs, &[(k.funcs[0].sym.0, k.small)]); }
}

#[test]
fn endless_loop_compiles() {
    let (mut b, _) = Builder::new(0, &[], Ty::Unit);
    let (l, _) = b.block(&[], 1);
    b.jump(l, &[]);
    b.at(l);
    b.end(Term::Jump(Edge { to: l, args: vec![] }));
    common::compile(&b.f);
}

/// Shapes other than long chains of branches: `n` is roughly the node count.
#[test]
fn compile_time_of_odd_shapes() {
    let u = Ty::U64;
    // One huge block where everything stays live to the end.
    let block = |n: usize| {
        let (mut b, p) = Builder::new(0, &[u, u], u);
        let mut v = p.clone();
        for k in 0..n / 2 { v.push(b.bin(if k % 3 == 0 { Mul } else { Xor }, v[k], v[k + 1], false)); }
        let mut s = v[0];
        for &x in &v[1..] { s = b.bin(Add, s, x, false); }
        b.ret(s);
        b.f
    };
    // Loops inside each other, 12 deep, one nest after the other.
    let nests = |n: usize| {
        let (mut b, p) = Builder::new(0, &[u, u], u);
        let mut s = p[0];
        for _ in 0..(n / 72).max(1) {
            let mut open = vec![];
            for d in 0..12 {
                let zero = b.konst(u, 0);
                let (head, q) = b.block(&[u, u], d + 1);
                b.jump(head, &[zero, s]);
                b.at(head);
                s = q[1];
                open.push((head, q[0], d));
            }
            while let Some((head, i, d)) = open.pop() {
                s = b.bin(Xor, s, i, false);
                s = b.bini(Mul, s, 7, false);
                let i = b.bini(Add, i, 1, false);
                let c = b.cmpi(CmpOp::Lt, i, 2);
                let (out, _) = b.block(&[], d);
                b.branch(c, (head, &[i, s]), (out, &[]));
                b.at(out);
            }
        }
        b.ret(s);
        b.f
    };
    // Loops that each rotate 40 values.
    let params = |n: usize| {
        let (mut b, p) = Builder::new(0, &[u, u], u);
        let mut v: Vec<Value> = (0..40).map(|k| b.bini(Add, p[k % 2], k as i64, false)).collect();
        for _ in 0..(n / 44).max(1) {
            let (head, q) = b.block(&[u; 40], 1);
            b.jump(head, &v);
            b.at(head);
            let x = b.bin(Add, q[0], q[39], false);
            let c = b.cmpi(CmpOp::Lt, x, 1 << 40);
            let mut next = q[1..].to_vec();
            next.push(x);
            let (out, _) = b.block(&[], 0);
            b.branch(c, (head, &next), (out, &[]));
            b.at(out);
            v = q;
        }
        let mut s = v[0];
        for &x in &v[1..] { s = b.bin(Xor, s, x, false); }
        b.ret(s);
        b.f
    };
    for (name, make) in [("block", &block as &dyn Fn(usize) -> tovi_ssa::Func), ("nests", &nests), ("params", &params)] {
        let time = |n: usize| {
            let f = make(n);
            let t = (0..3).map(|_| { let t = work(); std::hint::black_box(tovi_emit::emit(&f)); work() - t }).fold(f64::MAX, f64::min);
            t / f.nodes.len() as f64 * 1e9
        };
        let (small, large) = (time(1_000), time(60_000));
        println!("{name}: {small:.0} ns per node at 1000, {large:.0} at 60000");
        assert!(large < small * 6.0 + 1000.0, "{name}: {small} {large}");
        check(&[make(150)], &[(0, vec![1 << 38, 1 << 39])]);
    }
}

/// Time per node must not grow with the size of the function.
#[test]
fn compile_time_is_near_linear() {
    let make = |blocks: usize, live: usize, call: bool| {
        let u = Ty::U64;
        let (mut b, p) = Builder::new(0, &[u, u], u);
        let mut vals: Vec<Value> = (0..live).map(|k| b.bini(Mul, p[k % 2], k as i64 + 3, false)).collect();
        for k in 0..blocks {
            let c = b.cmpi(CmpOp::Lt, vals[k % live], k as i64);
            let ((s, _), (t, _), (j, q)) = (b.block(&[], 0), b.block(&[], 0), b.block(&[u], 0));
            b.branch(c, (s, &[]), (t, &[]));
            b.at(s);
            let x = b.bin(Add, vals[(k * 7) % live], vals[(k * 3 + 1) % live], false);
            b.jump(j, &[x]);
            b.at(t);
            let y = if call { b.call(CLOBBER1, &[vals[k % live]], u) } else { b.bini(Xor, vals[k % live], 5, false) };
            b.jump(j, &[y]);
            b.at(j);
            vals[(k * 5) % live] = q[0];
        }
        let mut s = vals[0];
        for &v in &vals[1..] { s = b.bin(Xor, s, v, false); }
        b.ret(s);
        b.f
    };
    for (live, call) in [(8, false), (30, true), (60, false), (200, true)] {
        let time = |f: &tovi_ssa::Func| {
            (0..3).map(|_| { let t = work(); std::hint::black_box(tovi_emit::emit(f)); work() - t }).fold(f64::MAX, f64::min) / f.nodes.len() as f64
        };
        let (small, large) = (time(&make(300, live, call)), time(&make(20_000, live, call)));
        println!("live {live} calls {call}: {:.0} ns per node at 300 diamonds, {:.0} at 20000", small * 1e9, large * 1e9);
        assert!(large < small * 6.0 + 1e-6, "{small} {large}");
    }
    check(&[make(300, 60, true)], &[(0, vec![3, 1 << 50])]);
}

// ---------------------------------------------------------------- Memory

/// The same value, but nothing is known about it any more.
fn opaque(b: &mut Builder, v: Value) -> Value {
    let ty = b.f.ty(v);
    let (next, p) = b.block(&[ty], 0);
    b.jump(next, &[v]);
    b.at(next);
    p[0]
}
fn plus(b: &mut Builder, a: Value, c: i64) -> Value { let c = b.konst(Ty::Usize, c); b.bin(Add, a, c, false) }

/// All types, through a slot and through a pointer, at offsets in reach of
/// each kind of instruction and out of reach of all.
#[test]
fn loads_and_stores() {
    for ty in TYPES.into_iter().chain([Ty::F64]) {
        let size = ty.size() as i64;
        for off in [0, size, 248, 256, 4088, 4096, 4096 * size, 4096 * size + 8, 65_536, 1 << 20] {
            for shape in 0..4 {
                for last in [ty, Ty::I64, Ty::U16] {
                    if last != ty && !ty.is_int() { continue; }
                    let (mut b, p) = Builder::new(0, &[ty, ty], last);
                    let base = b.slot(off as u32 + 24, 8);
                    let (base, off) = match shape {
                        0 => (base, off),
                        // The offset is partly or all negative.
                        1 => { let v = plus(&mut b, base, off + 8); (opaque(&mut b, v), -8) }
                        2 => (opaque(&mut b, base), off),
                        _ => { let v = opaque(&mut b, base); (plus(&mut b, v, off - 5), 5) }
                    };
                    let off = off as i32;
                    b.store(base, off, p[0]);
                    b.store(base, off + 8, p[1]);
                    let zero = b.konst(ty, 0);
                    b.store(base, off + 16, zero);
                    let (x, y, z) = (b.load(ty, base, off), b.load(ty, base, off + 8), b.load(ty, base, off + 16));
                    let c = b.cmp(CmpOp::Eq, y, z);
                    let v = b.select(c, x, y);
                    // Casts are part of a load where they can be.
                    let v = if last == ty { v } else {
                        let (x, y) = (b.cast(x, last), b.cast(y, last));
                        let t = b.bin(Xor, x, y, false);
                        let v = b.cast(v, last);
                        b.bin(Add, t, v, false)
                    };
                    b.ret(v);
                    let list = edges(ty);
                    let calls: Vec<_> = (0..list.len()).map(|i| (0, vec![list[i], list[i * 7 % list.len()]])).collect();
                    check(&[b.f], &calls);
                }
            }
        }
    }
}

/// Neighbouring loads and stores that must not become one instruction.
#[test]
fn accesses_kept_apart() {
    // The first load gives the address for the second.
    let (mut b, p) = Builder::new(0, &[Ty::Usize], Ty::Usize);
    let (first, second) = (b.slot(16, 8), b.slot(16, 8));
    let (seven, first) = (b.konst(Ty::Usize, 7), opaque(&mut b, first));
    b.store(first, 0, second);
    b.store(first, 8, seven);
    b.store(second, 8, p[0]);
    let next = b.load(Ty::Usize, first, 0);
    let v = b.load(Ty::Usize, next, 8);
    b.ret(v);
    check(&[b.f], &[(0, vec![5]), (0, vec![u64::MAX])]);
    // A jump arrives between the two.
    let (mut b, p) = Builder::new(0, &[Ty::U64, Ty::U64], Ty::U64);
    let at = b.slot(16, 8);
    let at = opaque(&mut b, at);
    b.store(at, 0, p[0]);
    let ((x, _), (y, _), (join, _)) = (b.block(&[], 0), b.block(&[], 0), b.block(&[], 0));
    let c = b.cmpi(CmpOp::Lt, p[0], 10);
    b.branch(c, (x, &[]), (y, &[]));
    for side in [x, y] {
        b.at(side);
        let v = b.bini(Mul, p[1], if side == x { 3 } else { 5 }, false);
        b.store(at, 0, v);
        b.jump(join, &[]);
    }
    b.at(join);
    b.store(at, 8, p[1]);
    let (v, w) = (b.load(Ty::U64, at, 0), b.load(Ty::U64, at, 8));
    let v = b.bini(Mul, v, 31, false);
    let v = b.bin(Add, v, w, false);
    b.ret(v);
    check(&[b.f], &[(0, vec![5, 9]), (0, vec![50, 9])]);
}

/// Indexes of all types and scales.
#[test]
fn indexed_access() {
    for ty in TYPES.into_iter().chain([Ty::F64]) {
        for index in INTS {
            for shape in 0..6 {
                let (mut b, p) = Builder::new(0, &[index, ty], ty);
                let stride = if shape == 5 { 24 } else { ty.size() as i64 };
                let base = b.slot(stride as u32 * 40 + 64, 8);
                let (c, n) = (b.konst(Ty::I32, 1), b.konst(Ty::Usize, stride * 40 + 64));
                b.call_c(CFn::Memset, &[base, c, n]);
                let base = match shape { 0 => base, 1 => plus(&mut b, base, 16), _ => opaque(&mut b, base) };
                let i = b.cast(p[0], Ty::Usize);
                let by = b.bini(if stride.count_ones() == 1 { Shl } else { Mul }, i, if stride.count_ones() == 1 { stride.ilog2() as i64 } else { stride }, false);
                let at = if shape == 3 { b.bin(Add, by, base, false) } else { b.bin(Add, base, by, false) };
                let at = if shape == 4 { plus(&mut b, at, 8) } else { at };
                b.store(at, 0, p[1]);
                let x = b.load(ty, at, 0);
                let y = b.load(ty, at, if shape == 5 { 16 } else { 0 });
                let c = b.cmp(CmpOp::Ne, x, y);
                let v = b.select(c, y, x);
                b.ret(v);
                let list = edges(ty);
                let calls: Vec<_> = (0..list.len()).map(|i| (0, vec![i as u64 % 40, list[i]])).collect();
                check(&[b.f], &calls);
            }
        }
    }
}

/// Indexes that a narrower type cuts first: `a[x as u8 as usize]`.
#[test]
fn cut_indexes() {
    for from in INTS {
        for via in INTS {
            for ty in [Ty::U8, Ty::I32, Ty::I64] {
                let (mut b, p) = Builder::new(0, &[from], ty);
                let base = b.slot(ty.size() * 40, 8);
                for k in 0..40 { let v = b.konst(ty, k); b.store(base, k as i32 * ty.size() as i32, v); }
                let base = opaque(&mut b, base);
                let i = b.cast(p[0], via);
                let i = b.cast(i, Ty::Usize);
                let by = b.bini(Shl, i, ty.size().ilog2() as i64, false);
                let at = b.bin(Add, base, by, false);
                let v = b.load(ty, at, 0);
                b.ret(v);
                let above = if via.bits() < 64 { !0 << via.bits() } else { 0 };
                let calls: Vec<_> = [0, 5, 39].iter().flat_map(|&i| [i, i | above, i | above << 1]).map(|i| (0, vec![mask(from, i)])).collect();
                check(&[b.f], &calls);
            }
        }
    }
}

/// Copies of every size, checked with what lies around them.
#[test]
fn copies() {
    let text: String = (0..1200).map(|k| (b'0' + (k * 7 % 75) as u8) as char).collect();
    for size in (0..=300).chain([511, 1000]) {
        let mut funcs = vec![];
        for (k, (from, to)) in [(0, 0), (16, 48), (1, 7), (128, 0), (800 - 8, 1040)].into_iter().enumerate() {
            let (mut b, _) = Builder::new(k as u32, &[], Ty::Unit);
            let s = b.str(&text);
            let from = if from + size > 1200 { 0 } else { from };
            let slot = b.slot(2200, 16);
            let (hash, n) = (b.konst(Ty::I32, b'#' as i64), b.konst(Ty::Usize, 2200));
            b.call_c(CFn::Memset, &[slot, hash, n]);
            let source = b.push(Op::StrAddr(s), Ty::Usize);
            let source = plus(&mut b, source, from);
            let place = plus(&mut b, slot, to);
            let place = if k % 2 == 1 { opaque(&mut b, place) } else { place };
            b.push(Op::Copy { to: place, from: source, size: size as u32, align: 1 }, Ty::Unit);
            // Onto itself, and once more to another place in the same slot.
            b.push(Op::Copy { to: place, from: place, size: size as u32, align: 1 }, Ty::Unit);
            if to + 2 * size <= 2200 { let next = plus(&mut b, place, size); b.push(Op::Copy { to: next, from: place, size: size as u32, align: 1 }, Ty::Unit); }
            b.push(Op::PrintBytes { addr: slot, len: n }, Ty::Unit);
            b.end(Term::Return(None));
            funcs.push(b.f);
        }
        let calls: Vec<_> = (0..funcs.len() as u32).map(|k| (k, vec![])).collect();
        check(&funcs, &calls);
    }
}

#[test]
fn bounds() {
    let u = Ty::Usize;
    all_pairs([u, u], u, |_, _| true, |b, x, y| { b.bounds(x, y); b.push(Op::PrintVal(x), Ty::Unit); y });
    all_pairs([Ty::I32, u], u, |_, _| true, |b, x, y| { let i = b.cast(x, u); b.bounds(i, y); b.bini(Mul, i, 3, false) });
    // Values that live on the stack by then, and several checks in one place.
    let (mut b, p) = Builder::new(0, &[u, u], u);
    let many: Vec<Value> = (0..40).map(|k| b.bini(Mul, p[k % 2], k as i64 + 1, false)).collect();
    let mut s = b.call(CLOBBER1, &[p[0]], u);
    for (k, &v) in many.iter().enumerate() { b.bounds(v, many[(k * 11 + 8) % 40]); s = b.bin(Xor, s, v, false); }
    for &v in &many { s = b.bin(Add, s, v, false); }
    b.ret(s);
    check(&[b.f], &[(0, vec![1, 1]), (0, vec![0, 5]), (0, vec![7, 9]), (0, vec![1, 100]), (0, vec![100, 1])]);
}

#[test]
fn printing_floats_and_bytes() {
    let tys = [Ty::F64, Ty::I8, Ty::U8, Ty::I16, Ty::U16, Ty::F64, Ty::Bool];
    let (mut b, p) = Builder::new(0, &tys, Ty::Unit);
    let pct = b.str("100% %f ");
    for digits in [0, 2, 17, 40] {
        for &v in &p {
            b.push(if b.f.ty(v) == Ty::F64 { Op::PrintFixed { a: v, digits } } else { Op::PrintVal(v) }, Ty::Unit);
            b.push(Op::PrintStr(pct), Ty::Unit);
        }
        b.push(Op::PrintVal(p[0]), Ty::Unit);
        let k = b.float([-0.0, f64::NAN, 1e21, 0.1][digits as usize % 4]);
        b.push(Op::PrintVal(k), Ty::Unit);
        b.push(Op::PrintFixed { a: k, digits }, Ty::Unit);
    }
    // Bytes, one of them NUL.
    let at = b.slot(8, 1);
    for (i, c) in [65, 0, 66, 10].into_iter().enumerate() { let c = b.konst(Ty::U8, c); b.store(at, i as i32, c); }
    let n = b.konst(Ty::Usize, 4);
    b.push(Op::PrintBytes { addr: at, len: n }, Ty::Unit);
    b.end(Term::Return(None));
    let list = edges(Ty::F64);
    check(&[b.f], &(0..list.len()).map(|i| (0, vec![list[i], 0x80, 0xFF, 0x8000, 0xFFFF, list[i * 5 % list.len()], 1])).collect::<Vec<_>>());
}

/// The text and its length, a number right behind the room for it, and values
/// of both kinds that live across the calls.
#[test]
fn formatting() {
    for ty in TYPES.into_iter().chain([Ty::F64]) {
        let list = edges(ty);
        let (mut funcs, mut calls) = (vec![], vec![]);
        for (i, &c) in list.iter().enumerate() {
            let sym = i as u32;
            let (mut b, p) = Builder::new(sym, &[ty, Ty::U64, Ty::F64], Ty::Usize);
            let c = b.push(Op::Const(c), ty);
            let nl = b.str("\n");
            let mut total = b.konst(Ty::Usize, 0);
            for (k, digits) in [0, 0, 0, 0, 7, 0].into_iter().enumerate() {
                if k > 3 && ty != Ty::F64 { break }
                let (a, debug, room) = (if k % 2 == 0 { p[0] } else { c }, k > 1, (FORMAT_ROOM + digits) as i32);
                // Aligned as text is, so not at all.
                let at = b.slot(room as u32 + 9, 1);
                let buf = b.bini(Add, at, 1, false);
                b.store(at, 0, p[1]);
                let last = b.cast(p[1], Ty::U8);
                for j in 0..8 { b.store(at, room + 1 + j, last); }
                let len = b.push(if k > 3 { Op::FormatFixed { a, digits, buf } } else { Op::Format { a, debug, buf } }, Ty::Usize);
                b.push(Op::PrintBytes { addr: buf, len }, Ty::Unit);
                b.push(Op::PrintStr(nl), Ty::Unit);
                total = b.bin(Add, total, len, false);
                for j in 0..8 { let x = b.load(Ty::U8, at, room + 1 + j); let x = b.cast(x, Ty::Usize); total = b.bin(Xor, total, x, false); }
            }
            b.push(Op::PrintVal(p[1]), Ty::Unit);
            b.push(Op::PrintVal(p[2]), Ty::Unit);
            b.ret(total);
            funcs.push(b.f);
            calls.push((sym, vec![list[i], 0x1234_5678_9ABC_DEF7, 1.5f64.to_bits()]));
            calls.push((sym, vec![list[i * 7 % list.len()], 3, (-0.0f64).to_bits()]));
        }
        check(&funcs, &calls);
    }
}

/// A message made by the program, in code of its own and in code inlined
/// from another function, whose line then counts. And leaving with a number.
#[test]
fn stopping() {
    let (mut funcs, mut calls) = (vec![], vec![]);
    for sym in 0..4u32 {
        let (mut b, p) = Builder::new(sym, &[Ty::Usize, Ty::I32], Ty::Usize);
        let text = b.str("50% of %s\0né");
        let at = b.push(Op::StrAddr(text), Ty::Usize);
        let out = b.str("before ");
        b.push(Op::PrintStr(out), Ty::Unit);
        let c = b.cmpi(CmpOp::Ne, p[0], 5);
        let ((stop, _), (on, _)) = (b.block(&[], 0), b.block(&[], 0));
        b.branch(c, (stop, &[]), (on, &[]));
        b.at(stop);
        if sym < 3 {
            // The length is all, part or nothing of it, and not known here.
            let loc = Loc { func: SymId(if sym == 1 { 0 } else { sym }), pos: Pos { line: 12 + sym, col: 70_000 } };
            let (addr, len) = if sym == 2 { (p[0], b.konst(Ty::Usize, 0)) } else { (at, p[0]) };
            b.push(Op::PanicBytes { addr, len, loc }, Ty::Unit);
        } else {
            let (two, n) = (b.konst(Ty::I32, 2), b.konst(Ty::Usize, 3));
            b.call_c(CFn::Write, &[two, at, n]);
            b.call_c(CFn::Exit, &[p[1]]);
        }
        b.at(on);
        b.ret(p[0]);
        funcs.push(b.f);
        for n in [0, 1, 5, 9, 12] { calls.push((sym, vec![n, n * 7])); }
    }
    check(&funcs, &calls);
}

/// Memory that is zero, grows and goes away.
#[test]
fn heap() {
    let (mut b, p) = Builder::new(0, &[Ty::Usize, Ty::U64], Ty::U64);
    let eight = b.konst(Ty::Usize, 8);
    let at = b.call_c(CFn::Calloc, &[p[0], eight]);
    let last = b.bini(Sub, p[0], 1, false);
    let last = b.bini(Shl, last, 3, false);
    let end = b.bin(Add, at, last, false);
    let zero = b.load(Ty::U64, end, 0);
    b.store(at, 0, p[1]);
    let size = b.bini(Mul, p[0], 16, false);
    let at = b.call_c(CFn::Realloc, &[at, size]);
    let first = b.load(Ty::U64, at, 0);
    let v = b.bin(Xor, first, zero, false);
    b.call_c(CFn::Free, &[at]);
    b.ret(v);
    check(&[b.f], &[(0, vec![1, 9]), (0, vec![3, !0]), (0, vec![100_000, 7])]);
}

/// Arguments of both kinds, in turns, to a function that reads all of them.
#[test]
fn mixed_arguments() {
    let tys = [Ty::F64, Ty::I64].repeat(8);
    let (mut b, p) = Builder::new(0, &tys, Ty::F64);
    let r = b.call(CLOBBER_MIX, &p, Ty::F64);
    // Every argument to another place of its kind.
    let turned: Vec<Value> = (0..16).map(|k| p[(k + 6) % 16]).collect();
    let s = b.call(CLOBBER_MIX, &turned, Ty::F64);
    let k = b.float(0.3);
    let mixed: Vec<Value> = (0..16).map(|i| match i { 0 => k, 2 => s, 4 => r, _ => p[15 - (i ^ 1)] }).collect();
    let mixed: Vec<Value> = mixed.iter().enumerate().map(|(i, &v)| if (i % 2 == 0) == (b.f.ty(v) == Ty::F64) { v } else { p[i] }).collect();
    let t = b.call(CLOBBER_MIX, &mixed, Ty::F64);
    let u = b.bin(Sub, r, s, false);
    let v = b.bin(Mul, u, t, false);
    b.ret(v);
    let args = |f: fn(usize) -> f64| (0..16).map(|k| if k % 2 == 0 { f(k).to_bits() } else { k as u64 * 1000 }).collect::<Vec<_>>();
    check(&[b.f], &[(0, args(|k| k as f64 + 0.25)), (0, args(|k| 1.0 / k as f64))]);
}

/// F64 and integer parameters that trade places around a loop, with more of
/// them than registers, and calls.
#[test]
fn mixed_swaps_and_pressure() {
    for n in [2usize, 3, 7, 20, 45] {
        for call in [false, true] {
            let (mut b, p) = Builder::new(0, &[Ty::F64, Ty::U64], Ty::F64);
            let zero = b.konst(Ty::U64, 0);
            let mut init = vec![];
            for k in 0..n {
                let c = b.float(k as f64 * 0.75 - 3.0);
                init.push(b.bin(Add, p[0], c, false));
                init.push(b.bini(Mul, p[1], k as i64 + 3, false));
            }
            init.push(zero);
            let tys: Vec<Ty> = init.iter().map(|&v| b.f.ty(v)).collect();
            let (head, h) = b.block(&tys, 1);
            let (exit, _) = b.block(&[], 0);
            b.jump(head, &init);
            b.at(head);
            let i = b.bini(Add, h[2 * n], 1, false);
            let mut next: Vec<Value> = (0..2 * n).map(|k| h[(k + 2) % (2 * n)]).collect();
            if call { next[0] = b.call(CLOBBER_F, &[h[2]], Ty::F64); next[1] = b.call(CLOBBER1, &[h[1]], Ty::U64); }
            else { let t = b.bin(Mul, h[0], h[2], false); next[0] = b.bin(Sub, t, h[2 * n - 2], false); }
            next.push(i);
            let c = b.cmpi(CmpOp::Lt, i, 9);
            b.branch(c, (head, &next), (exit, &[]));
            b.at(exit);
            let mut s = h[0];
            for k in 0..n {
                let x = b.cast(h[2 * k + 1], Ty::F64);
                let t = b.bin(Div, h[2 * k], x, false);
                s = b.bin(Add, s, t, false);
            }
            b.ret(s);
            check(&[b.f], &[(0, vec![0.5f64.to_bits(), 3]), (0, vec![(-1e10f64).to_bits(), 1 << 40])]);
        }
    }
}

/// Follows sp through the prologue of functions with big frames: between two
/// places that are touched there must never be a whole page, or a guard page
/// could be stepped over.
#[test]
fn big_frames_touch_every_page() {
    use tovi_codegen::enc::{RET, SP};
    for size in [100u32, 4000, 4100, 16_000, 16_384, 16_400, 20_481, 50_000, 65_536, 81_920, 100_001, 1 << 20, 100 << 20, 3 << 30, u32::MAX - 100] {
        for call in [false, true] {
            let (mut b, p) = Builder::new(0, &[Ty::Usize, Ty::I32], Ty::I32);
            let (a, small) = (b.slot(size, 16), b.slot(8, 8));
            let at = b.bin(Add, a, p[0], false);
            b.store(at, 0, p[1]);
            b.store(small, 4, p[1]);
            let v = if call { b.call(CLOBBER1, &[p[0]], Ty::U64) } else { p[0] };
            let v = b.cast(v, Ty::I32);
            let (x, y) = (b.load(Ty::I32, at, 0), b.load(Ty::I32, small, 4));
            let v = b.bin(Add, x, v, false);
            let v = b.bin(Add, y, v, false);
            b.ret(v);
            if size < 1 << 20 { check(&[b.f.clone()], &[(0, vec![0, 5]), (0, vec![size as u64 / 4 * 4 - 4, 6])]); }
            let code = common::compile(&b.f).code;
            let code = code.arm64();
            // The caller may have left 4096 bytes of its own untouched.
            let (mut sp, mut touched, mut x16, mut pc, mut low) = (0i64, 4096i64, 0u64, 0usize, 0i64);
            loop {
                let w = code[pc];
                pc += 1;
                let (n, d) = (w >> 5 & 31, w & 31);
                let imm = (w >> 10 & 0xFFF) as i64;
                if w >> 24 == 0xD1 && (n, d) == (SP, SP) { sp -= if w >> 22 & 1 != 0 { imm << 12 } else { imm }; }
                else if matches!(w >> 22, 0x3E4 | 0x3E5) && n == SP || w >> 22 == 0xA900_0000 >> 22 && n == SP { touched = touched.min(sp); }
                else if w >> 22 == 0xA980_0000 >> 22 && n == SP { sp += ((w >> 15 & 0x7F) as i64 - 128) * 8; touched = sp; }
                else if w >> 23 == 0xD280_0000 >> 23 && d == 16 || w >> 23 == 0x5280_0000 >> 23 && d == 16 { x16 = ((w >> 5 & 0xFFFF) as u64) << (16 * (w >> 21 & 3)); }
                else if w >> 23 == 0x7280_0000 >> 23 && d == 16 { x16 |= ((w >> 5 & 0xFFFF) as u64) << (16 * (w >> 21 & 3)); }
                else if w >> 23 == 0x1280_0000 >> 23 && d == 16 { x16 = !((w >> 5 & 0xFFFF) << (16 * (w >> 21 & 3))) as u64; }
                else if w == 0xF100_0610 { x16 -= 1; }
                else if w == 0x54FF_FFA1 { if x16 != 0 { pc -= 4; } }
                else if w == 0xCB30_63FF { sp -= x16 as i64; }
                else if low != 0 || w == RET { break; }
                assert!(touched - sp <= 16_384, "size {size}: sp {sp}, touched {touched}");
                if sp <= -(size as i64) { low = sp; }
            }
            // What it calls relies on the first limit. One that calls nothing only has to stay above the guard page.
            assert!(low != 0 && touched - low <= if call { 4096 + 160 } else { 8192 }, "size {size}: sp {low}, touched {touched}");
        }
    }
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
            all_pairs([ty, ret], ret, |_, _| true, |b, x, _| b.push(Op::Bit { op, a: x }, ret));
            all_pairs([ty, ret], ret, |_, _| true, |b, x, y| { let r = b.push(Op::Bit { op, a: x }, ret); b.bin(Xor, r, y, false) });
        }
        for left in [false, true] {
            all_pairs([ty, Ty::U32], ty, |_, _| true, |b, x, y| b.push(Op::Rotate { left, a: x, b: y }, ty));
            all_pairs([ty, Ty::U32], ty, |_, _| true, |b, x, y| {
                let s = b.bin(Add, x, x, false);
                b.push(Op::Rotate { left, a: s, b: y }, ty)
            });
        }
    }
}

#[test]
fn reused_emitter() {
    let t = Ty::U64;
    let (mut a, p) = Builder::new(0, &[t], t);
    let addr = a.slot(8, 8);
    a.store(addr, 0, p[0]);
    let live: Vec<_> = (0..40).map(|_| a.load(t, addr, 0)).collect();
    let mut sum = a.call(CLOBBER1, &p, t);
    for v in live { sum = a.bin(Add, sum, v, true); }
    a.ret(sum);
    a.f.tables.push(Table { bytes: vec![1; 8], ..Table::default() }.into());
    let (mut b, p) = Builder::new(1, &[t], t);
    b.ret(p[0]);
    let (mut c, _) = Builder::new(2, &[], Ty::Unit);
    let (msg, loc) = (c.str("panic after spills"), c.loc());
    c.end(Term::Panic { msg, loc });
    for f in [&a.f, &b.f, &a.f, &c.f, &b.f, &c.f, &a.f] {
        // emit_checked constructs a fresh emitter and checks the assignments.
        assert_eq!(tovi_emit::emit(f), tovi_emit::emit_checked(f).unwrap());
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
    let mut funcs = vec![];
    let mut calls = vec![];
    for op in [BinOp::Add, BinOp::Sub, BinOp::Mul, BinOp::Div, BinOp::Rem] {
        let sym = funcs.len() as u32;
        let (mut b, p) = Builder::new(sym, &[Ty::F32, Ty::F32], Ty::F32);
        let r = b.bin(op, p[0], p[1], false);
        b.ret(r);
        funcs.push(b.f);
        for &a in &f32_edges { for &c in &f32_edges[..12] { calls.push((sym, vec![a, c])); } }
    }
    for op in [CmpOp::Eq, CmpOp::Ne, CmpOp::Lt, CmpOp::Le, CmpOp::Gt, CmpOp::Ge] {
        let sym = funcs.len() as u32;
        let (mut b, p) = Builder::new(sym, &[Ty::F32, Ty::F32], Ty::Bool);
        let r = b.cmp(op, p[0], p[1]);
        b.ret(r);
        funcs.push(b.f);
        for &a in &f32_edges[..16] { for &c in &f32_edges[..16] { calls.push((sym, vec![a, c])); } }
    }
    for op in [FloatOp::Sqrt, FloatOp::Abs, FloatOp::Floor, FloatOp::Ceil, FloatOp::Trunc, FloatOp::Round] {
        let sym = funcs.len() as u32;
        let (mut b, p) = Builder::new(sym, &[Ty::F32], Ty::F32);
        let r = b.push(Op::Float { op, a: p[0] }, Ty::F32);
        b.ret(r);
        funcs.push(b.f);
        for &a in &f32_edges { calls.push((sym, vec![a])); }
    }
    // Select + Neg + f32<->f64 + f32<->ints
    let sym = funcs.len() as u32;
    let (mut b, p) = Builder::new(sym, &[Ty::F32, Ty::F32], Ty::F32);
    let c = b.cmp(CmpOp::Lt, p[0], p[1]);
    let loc = b.loc();
    let neg = b.push(Op::Neg { a: p[0], trap: false, loc }, Ty::F32);
    let r = b.select(c, neg, p[1]);
    b.ret(r);
    funcs.push(b.f);
    for &a in &f32_edges[..16] { for &c in &f32_edges[..16] { calls.push((sym, vec![a, c])); } }
    for to in INTS.into_iter().chain([Ty::F64, Ty::F32]) {
        let sym = funcs.len() as u32;
        let (mut b, p) = Builder::new(sym, &[Ty::F32], to);
        let r = b.cast(p[0], to);
        b.ret(r);
        funcs.push(b.f);
        for &a in &f32_edges { calls.push((sym, vec![a])); }
    }
    for from in INTS.into_iter().chain([Ty::F64]) {
        let sym = funcs.len() as u32;
        let (mut b, p) = Builder::new(sym, &[from], Ty::F32);
        let r = b.cast(p[0], Ty::F32);
        b.ret(r);
        funcs.push(b.f);
        for v in edges(from) { calls.push((sym, vec![v])); }
    }
    // 4 x f32 NEON Packet Fill + Op::Vector Add/Sub/Mul/Div + 4-byte loads/stores
    for lane_op in [tovi_ssa::Lane::Add, tovi_ssa::Lane::Sub, tovi_ssa::Lane::Mul, tovi_ssa::Lane::Div] {
        use tovi_ssa::Lane::*;
        let sym = funcs.len() as u32;
        let (mut b, p) = Builder::new(sym, &[Ty::F32, Ty::F32], Ty::F32);
        let (sa, sb, sc) = (b.slot(16, 4), b.slot(16, 4), b.slot(16, 4));
        b.push(Op::Packet { kind: tovi_ssa::Packet::Fill, lane: Ty::F32, a: sa, b: Some(p[0]) }, Ty::Unit);
        b.push(Op::Packet { kind: tovi_ssa::Packet::Fill, lane: Ty::F32, a: sb, b: Some(p[1]) }, Ty::Unit);
        b.push(Op::Vector { bytes: 16, e: tovi_ssa::Expr([B, C, lane_op, End, End, End, End]), store: true, lane: Ty::F32, a: sc, b: sa, c: sb }, Ty::Unit);
        let mut acc = b.load(Ty::F32, sc, 0);
        for off in [4, 8, 12] { let v = b.load(Ty::F32, sc, off); acc = b.bin(BinOp::Add, acc, v, false); }
        b.ret(acc);
        funcs.push(b.f);
        for &a in &f32_edges[..10] { for &c in &f32_edges[..10] { calls.push((sym, vec![a, c])); } }
    }
    check(&funcs, &calls);
}

#[test]
fn neighbour_accesses_pair_only_outside_loops() {
    for looping in [false, true] {
        let (mut b, p) = Builder::new(0, &[Ty::Usize, Ty::Usize], Ty::U64);
        let (body, _) = b.block(&[], looping as u32);
        let (exit, _) = b.block(&[], 0);
        b.jump(body, &[]);
        b.at(body);
        let x = b.load(Ty::U64, p[0], 0);
        let y = b.load(Ty::U64, p[0], 8);
        b.store(p[1], 0, x);
        b.store(p[1], 8, y);
        if looping {
            let again = b.cmpi(CmpOp::Ne, x, 0);
            b.branch(again, (body, &[]), (exit, &[]));
        } else { b.jump(exit, &[]); }
        b.at(exit);
        b.ret(y);
        let code = common::compile(&b.f).code;
        let code = code.arm64();
        for pair in [0xa9400000, 0xa9000000] {
            assert_eq!(code.iter().any(|w| w & 0xffc00000 == pair), !looping, "{code:x?}");
        }
    }
}

#[test]
fn carry_add_sub() {
    let mut funcs = vec![];
    let mut calls = vec![];
    // High word of 128-bit add: (a_hi + b_hi) + ((a_lo + b_lo) < a_lo) as u64 -> adds + adc
    {
        let (mut b, p) = Builder::new(0, &[Ty::U64, Ty::U64, Ty::U64, Ty::U64], Ty::U64);
        let lo = b.bin(Add, p[0], p[2], false);
        let c = b.cmp(CmpOp::Lt, lo, p[0]);
        let cu = b.push(Op::Cast(c), Ty::U64);
        let hi0 = b.bin(Add, p[1], p[3], false);
        let hi = b.bin(Add, hi0, cu, false);
        b.ret(hi);
        let code = common::compile(&b.f).code;
        let code = code.arm64();
        assert!(code.iter().any(|w| w & 0xFFE0_FC00 == 0x9A00_0000), "expected adc in {code:x?}");
        funcs.push(b.f);
    }
    // High word of 128-bit sub: (a_hi - b_hi) - (a_lo < b_lo) as u64 -> subs + sbc
    {
        let (mut b, p) = Builder::new(1, &[Ty::U64, Ty::U64, Ty::U64, Ty::U64], Ty::U64);
        let br = b.cmp(CmpOp::Lt, p[0], p[2]);
        let bru = b.push(Op::Cast(br), Ty::U64);
        let hi0 = b.bin(Sub, p[1], p[3], false);
        let hi = b.bin(Sub, hi0, bru, false);
        b.ret(hi);
        let code = common::compile(&b.f).code;
        let code = code.arm64();
        assert!(code.iter().any(|w| w & 0xFFE0_FC00 == 0xDA00_0000), "expected sbc in {code:x?}");
        funcs.push(b.f);
    }
    let edges = [0u64, 1, 2, u64::MAX - 1, u64::MAX, 1 << 63, (1 << 63) - 1, 0x1234_5678_9abc_def0];
    for &alo in &edges {
        for &blo in &edges {
            for &(ahi, bhi) in &[(0, 0), (1, 0), (0, 1), (u64::MAX, 0), (0, u64::MAX), (u64::MAX, u64::MAX), (1 << 63, 1 << 63)] {
                calls.push((0, vec![alo, ahi, blo, bhi]));
                calls.push((1, vec![alo, ahi, blo, bhi]));
            }
        }
    }
    check(&funcs, &calls);
}

/// Seconds of processor time of this thread, so that a busy computer does not make a test fail.
fn work() -> f64 {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" { fn clock_gettime_nsec_np(clock: u32) -> u64; }
        const THREAD_CPUTIME: u32 = 16;
        unsafe { clock_gettime_nsec_np(THREAD_CPUTIME) as f64 / 1e9 }
    }
    #[cfg(target_os = "linux")]
    {
        #[repr(C)]
        struct Timespec { tv_sec: i64, tv_nsec: i64 }
        unsafe extern "C" { fn clock_gettime(clock: i32, tp: *mut Timespec) -> i32; }
        const CLOCK_THREAD_CPUTIME_ID: i32 = 3;
        let mut ts = Timespec { tv_sec: 0, tv_nsec: 0 };
        unsafe { clock_gettime(CLOCK_THREAD_CPUTIME_ID, &mut ts); }
        ts.tv_sec as f64 + ts.tv_nsec as f64 / 1e9
    }
}

#[test]
fn reversed_comparison_before_branch() {
    for ty in [Ty::I32, Ty::U64, Ty::F64] {
        for op in [CmpOp::Eq, CmpOp::Ne, CmpOp::Lt, CmpOp::Ge] {
            let (mut b, p) = Builder::new(0, &[ty, ty], Ty::I32);
            let lt = b.cmp(CmpOp::Lt, p[0], p[1]);
            let n = b.cast(lt, Ty::I32);
            let cond = b.cmp(op, p[1], p[0]);
            let (yes, _) = b.block(&[], 0);
            let (no, _) = b.block(&[], 0);
            b.branch(cond, (yes, &[]), (no, &[]));
            b.at(yes);
            let v = b.bini(Add, n, 2, false);
            b.ret(v);
            b.at(no);
            b.ret(n);
            let vals = edges(ty);
            let calls: Vec<_> = vals.iter().flat_map(|&x| vals.iter().map(move |&y| (0, vec![x, y]))).collect();
            check(&[b.f], &calls);
        }
    }
}
