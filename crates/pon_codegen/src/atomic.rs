//! AArch64 atomics for Apple silicon (FEAT_LSE). The two generators arrange
//! x0 = address, x1 = operand or expected, x2 = desired, result in x0.
//! Dynamic orders have already been checked and may be strengthened to SeqCst.
use pon_ir::{AtomicOp, Ty};

pub fn emit(code: &mut Vec<u32>, op: AtomicOp, ty: Ty, order: u64, failure: u64) {
    use AtomicOp::*;
    if op == CompilerFence { return }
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
        CompareExchange => {
            code.push(size | 0x08a17c02 | (acquire as u32) << 22 | (release as u32) << 15);
            code.push(x | 0x2a0103e0); // mov x0,x1
        }
        Nand => {
            // No LSE NAND. Keep the original value in x2 through retries.
            code.push(size | 0x085f7c02 | (acquire as u32) << 15); // ld[a]xr
            code.push(x | 0x0a020023); // and x3,x1,x2
            code.push(x | 0x2a2303e3); // mvn x3,x3
            code.push(size | 0x08047c03 | (release as u32) << 15); // st[l]xr w4,x3,[x0]
            code.push(0x35ffff84); // cbnz w4,-16
            code.push(x | 0x2a0203e0);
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
