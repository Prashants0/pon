//! Decimals and small integers: every rule that is right for one type and
//! wrong for another, on the numbers where it shows.
mod common;
use common::{compare, random::{INTS, Rng, TYPES, value}};
use pon_ir::*;
use pon_opt::{Options, optimize, pass};
use pon_ssa::Op;

/// A function that prints the result of each piece of code, given its parameters.
fn print_all(params: &[Ty], pieces: &[&dyn Fn(&mut Vec<Inst>) -> (Ty, Value)]) -> IrFn {
    let mut insts: Vec<Inst> = (0..params.len() as u32).map(|l| Inst::Get(Local(l))).collect();
    for p in pieces {
        let (ty, a) = p(&mut insts);
        insts.push(Inst::PrintVal { ty, a });
        insts.push(Inst::PrintStr(0));
    }
    let blocks = vec![Block { start: 0, end: insts.len() as u32, term: Term::Return(None), loop_depth: 0 }];
    IrFn { sym: SymId(0), locals: params.to_vec(), param_count: params.len() as u32, ret: Ty::Unit, insts, blocks, slots: vec![], promises: vec![], strs: vec![" ".into()] }
}
fn add(i: &mut Vec<Inst>, inst: Inst) -> Value { i.push(inst); Value(i.len() as u32 - 1) }
fn check(f: IrFn, args: &[Vec<u64>]) {
    for passes in [u32::MAX, pass::SIMPLIFY, pass::SIMPLIFY | pass::RANGES, pass::DIVISION | pass::STRENGTH, pass::SELECT] {
        if let Err(e) = compare(std::slice::from_ref(&f), f.sym, args, Options { overflow_checks: false, passes }, 100_000) { panic!("passes {passes:#x}: {e}") }
    }
}

const SPECIAL: [f64; 22] = [
    0.0, -0.0, 1.0, -1.0, 2.0, -2.0, 0.5, -0.5, 1.5, 2.5, 3.0, 1e16, -7.25, 0.1, 1e300, f64::MAX, f64::MIN_POSITIVE, 5e-324,
    f64::INFINITY, f64::NEG_INFINITY, f64::NAN, 4294967296.0,
];

#[test]
fn decimals() {
    let args: Vec<Vec<u64>> = SPECIAL.iter().flat_map(|a| SPECIAL.iter().map(|b| vec![a.to_bits(), b.to_bits()])).collect();
    let (ty, x, y, pos) = (Ty::F64, Value(0), Value(1), Pos::default());
    let bin = |i: &mut Vec<Inst>, op, a, b| add(i, Inst::Bin { op, ty, a, b, trap: false, pos });
    let neg = |i: &mut Vec<Inst>, a| add(i, Inst::Neg { ty, a, trap: false, pos });
    let ops = [BinOp::Add, BinOp::Sub, BinOp::Mul, BinOp::Div, BinOp::Rem];
    for op in ops {
        // With each constant on each side, and with negated operands.
        let mut consts = SPECIAL.to_vec();
        consts.extend([4.0, 0.25, 2f64.powi(1022), 2f64.powi(1023), 2f64.powi(-1022), 2f64.powi(-1023), 9.0, 10.0]);
        for c in consts {
            let k = |i: &mut Vec<Inst>| add(i, Inst::Const { ty, bits: c.to_bits() });
            check(print_all(&[ty, ty], &[
                &|i| { let c = k(i); (ty, bin(i, op, x, c)) },
                &|i| { let c = k(i); (ty, bin(i, op, c, x)) },
                &|i| { let c = k(i); let v = bin(i, op, x, c); (ty, bin(i, op, v, c)) },
            ]), &args[..SPECIAL.len() * SPECIAL.len()].iter().step_by(SPECIAL.len()).cloned().collect::<Vec<_>>());
        }
        for op2 in ops {
            check(print_all(&[ty, ty], &[
                &|i| { let v = bin(i, op, x, y); (ty, bin(i, op2, v, y)) },
                &|i| { let v = bin(i, op, x, y); (ty, bin(i, op2, x, v)) },
                &|i| { let v = bin(i, op, y, x); let v = neg(i, v); (ty, bin(i, op2, v, x)) },
                &|i| { let (a, b) = (neg(i, x), neg(i, y)); let v = bin(i, op, a, y); let w = bin(i, op2, x, b); (ty, bin(i, op, v, w)) },
                &|i| { let a = neg(i, x); (ty, bin(i, op, a, a)) },
                &|i| (ty, bin(i, op, x, x)),
            ]), &args);
        }
    }
    let cmps = [CmpOp::Eq, CmpOp::Ne, CmpOp::Lt, CmpOp::Le, CmpOp::Gt, CmpOp::Ge];
    for op in cmps { for op2 in cmps {
        let cmp = |i: &mut Vec<Inst>, op, a, b| add(i, Inst::Cmp { op, ty, a, b });
        let not = |i: &mut Vec<Inst>, a| add(i, Inst::Not { ty: Ty::Bool, a });
        check(print_all(&[ty, ty], &[
            &|i| { let v = cmp(i, op, x, y); (Ty::Bool, not(i, v)) },
            &|i| { let v = cmp(i, op, x, x); (Ty::Bool, not(i, v)) },
            &|i| { let (a, b) = (cmp(i, op, x, y), cmp(i, op2, y, x)); (Ty::Bool, add(i, Inst::Bin { op: BinOp::Xor, ty: Ty::Bool, a, b, trap: false, pos })) },
            &|i| { let z = add(i, Inst::Const { ty, bits: 0 }); let (a, b) = (cmp(i, op, x, z), cmp(i, op2, z, y)); (Ty::Bool, add(i, Inst::Bin { op: BinOp::And, ty: Ty::Bool, a, b, trap: false, pos })) },
        ]), &args);
        // One comparison under another: if a op b { a op2 b } else { b op2 a }.
        let mut f = print_all(&[ty, ty], &[]);
        for (then, a, b) in [(0, 0, 1), (1, 0, 1), (2, 1, 0)] {
            let at = f.insts.len() as u32;
            let start = if then == 0 { 0 } else { at };
            f.insts.extend([Inst::Get(Local(a)), Inst::Get(Local(b)), Inst::Cmp { op: if then == 0 { op } else { op2 }, ty, a: Value(at), b: Value(at + 1) }]);
            if then > 0 { f.insts.push(Inst::PrintVal { ty: Ty::Bool, a: Value(at + 2) }) }
            let b = Block { start, end: f.insts.len() as u32, loop_depth: 0, term: if then == 0 { Term::Branch { cond: Value(at + 2), then: BlockId(1), els: BlockId(2) } } else { Term::Return(None) } };
            if then == 0 { f.blocks[0] = b } else { f.blocks.push(b) }
        }
        check(f, &args);
    } }
    let round = [FloatOp::Sqrt, FloatOp::Abs, FloatOp::Floor, FloatOp::Ceil, FloatOp::Trunc, FloatOp::Round];
    for op in round { for op2 in round {
        check(print_all(&[ty, ty], &[
            &|i| { let v = add(i, Inst::Float { op, a: x }); (ty, add(i, Inst::Float { op: op2, a: v })) },
            &|i| { let v = neg(i, x); (ty, add(i, Inst::Float { op, a: v })) },
        ]), &args);
    } }
    // A power of two divides as well as its reciprocal multiplies, but 3 does not.
    for (c, left) in [(8.0, 0), (-0.125, 0), (3.0, 1), (2f64.powi(1023), 1)] {
        let f = print_all(&[ty], &[&|i| { let c = add(i, Inst::Const { ty, bits: f64::to_bits(c) }); (ty, bin(i, BinOp::Div, x, c)) }]);
        let f = optimize(&f, &|_| None, Options::default()).func;
        assert_eq!(f.nodes.iter().filter(|n| matches!(n.op, Op::Bin { op: BinOp::Div, .. })).count(), left);
    }
}

#[test]
fn chains_of_casts() {
    let mut r = Rng(7);
    let ok = |a: Ty, b: Ty| if a == Ty::F64 || b == Ty::F64 { a != Ty::Bool && b != Ty::Bool } else { b != Ty::Bool || a == Ty::Bool };
    for a in TYPES {
        let mut args: Vec<Vec<u64>> = (0..60).map(|_| vec![value(&mut r, a)]).collect();
        if a == Ty::F64 { args.extend([127.0, 128.0, 255.5, 256.0, -128.9, -129.0, 65535.9, 2147483647.5, 9.3e18, 1.9e19].map(|x: f64| vec![x.to_bits()])) }
        for b in TYPES { for c in TYPES {
            if !ok(a, b) || !ok(b, c) { continue }
            let cast = |i: &mut Vec<Inst>, from, to, a| add(i, Inst::Cast { from, to, a });
            check(print_all(&[a], &[
                &|i| { let v = cast(i, a, b, Value(0)); (c, cast(i, b, c, v)) },
                &|i| {
                    // With little left of the number, more steps are exact.
                    let v = if a.is_int() { let k = add(i, Inst::Const { ty: a, bits: 15 }); add(i, Inst::Bin { op: BinOp::And, ty: a, a: Value(0), b: k, trap: false, pos: Pos::default() }) } else { Value(0) };
                    let v = cast(i, a, b, v);
                    let v = cast(i, b, c, v);
                    let k = add(i, Inst::Const { ty: c, bits: 1 });
                    let less = add(i, Inst::Cmp { op: CmpOp::Lt, ty: c, a: v, b: k });
                    i.push(Inst::PrintVal { ty: c, a: v });
                    (Ty::Bool, less)
                },
            ]), &args);
        } }
    }
}

#[test]
fn shifts_and_products_of_small_integers() {
    let mut r = Rng(9);
    for ty in INTS {
        let w = ty.bits() as u64;
        let args: Vec<Vec<u64>> = (0..40).map(|_| vec![value(&mut r, ty), value(&mut r, ty)]).collect();
        let pos = Pos::default();
        let ops = [BinOp::Shl, BinOp::Shr];
        for (a, b) in [(1, 1), (3, w - 3), (w - 1, w - 1), (w, 1), (w + 1, 2), (2, 2)] {
            for op in ops { for op2 in ops {
                let shift = |i: &mut Vec<Inst>, op, a, by| { let b = add(i, Inst::Const { ty: Ty::U64, bits: by }); add(i, Inst::Bin { op, ty, a, b, trap: false, pos }) };
                let times = |i: &mut Vec<Inst>, op, a, by| { let b = add(i, Inst::Const { ty, bits: common::mask(ty) & by }); add(i, Inst::Bin { op, ty, a, b, trap: false, pos }) };
                check(print_all(&[ty, ty], &[
                    &|i| { let v = shift(i, op, Value(0), a); (ty, shift(i, op2, v, b)) },
                    &|i| { let v = times(i, BinOp::Mul, Value(0), 1 << (a % w) | 1); (ty, shift(i, op, v, b)) },
                    &|i| { let v = times(i, BinOp::Add, Value(0), 1 << (w - 1)); (ty, times(i, BinOp::Sub, v, a)) },
                    &|i| { let v = shift(i, op, Value(0), a); (ty, times(i, BinOp::Mul, v, !0 - b)) },
                ]), &args);
            } }
        }
    }
}
