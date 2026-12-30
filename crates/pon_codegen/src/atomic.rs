//! AArch64 atomics with and without FEAT_LSE. The two generators arrange
//! x0 = address, x1 = operand or expected, x2 = desired, result in x0.
//! Dynamic orders have already been checked and may be strengthened to SeqCst.
use pon_ir::{AtomicOp, Ty};

pub fn emit(code: &mut Vec<u32>, lse: bool, op: AtomicOp, ty: Ty, order: u64, failure: u64) {
    use AtomicOp::*;
    if op == CompilerFence {
        if order == pon_ir::SPIN { code.push(0xd5033fdf) } // isb
        return
    }
    if op == Fence {
        code.push(if order == 1 { 0xd50339bf } else { 0xd5033bbf }); // dmb ishld / ish
        return
    }
    let size = ty.size().ilog2() << 30;
    let x = if ty.size() == 8 { 1 << 31 } else { 0 };
    let acquire = matches!(order, 1 | 3 | 4) || op == CompareExchange && failure != 0;
    let release = matches!(order, 2..=4);
    match op {
        Load => code.push(size | if acquire { 0x08dffc00 } else { 0x39400000 }), // ldar / ldr
        Store => { code.push(size | if release { 0x089ffc01 } else { 0x39000001 }); return }
        _ if !lse || op == Nand => {
            // x5 holds the old bits, x3 the new value. Retry a lost reservation.
            // A narrow signed CAS compares the low bits, not the ABI extension.
            if ty.size() < 4 && matches!(op, CompareExchange | Min | Max) {
                let signed = op != CompareExchange && ty.is_signed();
                code.push(if signed { 0x13001c21 } else { 0x53001c21 } | ((ty.size() as u32 - 1) << 13));
            }
            let retry = code.len();
            code.push(size | 0x085f7c05 | (acquire as u32) << 15); // ld[a]xr
            match op {
                Swap => code.push(x | 0x2a0103e3),
                Add => code.push(x | 0x0b0100a3),
                Sub => code.push(x | 0x4b0100a3),
                And | Nand => {
                    code.push(x | 0x0a0100a3);
                    if op == Nand { code.push(x | 0x2a2303e3) }
                }
                Or => code.push(x | 0x2a0100a3),
                Xor => code.push(x | 0x4a0100a3),
                CompareExchange => {
                    code.push(x | 0x6b0100bf); // cmp
                    code.push(0x540000a1); // b.ne to clrex
                    code.push(x | 0x2a0203e3);
                }
                Min | Max => {
                    if ty == Ty::I8 { code.push(0x13001ca5) }
                    if ty == Ty::I16 { code.push(0x13003ca5) }
                    code.push(x | 0x6b0100bf);
                    let cond = match (ty.is_signed(), op == Min) {
                        (true, true) => 11, (true, false) => 12, (false, true) => 3, (false, false) => 8,
                    };
                    code.push(x | 0x1a8100a3 | cond << 12); // csel
                }
                _ => unreachable!(),
            }
            code.push(size | 0x08047c03 | (release as u32) << 15); // st[l]xr
            let back = retry as i32 - code.len() as i32;
            code.push(0x35000004 | (back as u32 & 0x7ffff) << 5); // cbnz w4,retry
            if op == CompareExchange { code.extend([0x14000002, 0xd5033f5f]) } // b done; clrex
            code.push(x | 0x2a0503e0);
        }
        CompareExchange => {
            code.push(size | 0x08a17c02 | (acquire as u32) << 22 | (release as u32) << 15);
            code.push(x | 0x2a0103e0); // mov x0,x1
        }
        _ => {
            // LSE encodes ADD, CLR, EOR, SET, SMAX, SMIN, UMAX, UMIN, SWP in order.
            let kind = match op {
                Add => 0,
                Sub => { code.push(x | 0x4b0103e1); 0 } // neg
                And => { code.push(x | 0x2a2103e1); 1 } // mvn
                Xor => 2, Or => 3,
                Max | Min => 4 + 2 * !ty.is_signed() as u32 + (op == Min) as u32,
                Swap => 8,
                _ => unreachable!(),
            };
            code.push(size | 0x38210002 | kind << 12 | (acquire as u32) << 23 | (release as u32) << 22);
            code.push(x | 0x2a0203e0);
        }
    }
    match ty { Ty::I8 => code.push(0x13001c00), Ty::I16 => code.push(0x13003c00), _ => {} }
}
