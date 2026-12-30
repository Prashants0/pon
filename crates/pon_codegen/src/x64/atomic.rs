//! x86-64 atomics (TSO memory model).
//!
//! Convention (shared between debug and release backends):
//! - `rdi` = address
//! - `rsi` = operand or expected value
//! - `rdx` = desired value (for `CompareExchange`)
//! - result in `rax` (extended to Pon ABI: `i8`/`i16` sign-extended to 32 bits,
//!   `u8`/`bool`/`u16`/`u32` zero-extended to 64 bits)
//! - clobbers `rax`, `rcx`, `r11`, and flags.
//!
//! Dynamic orderings have already been validated and may be strengthened to `SeqCst` (4).
//! Ordering codes: 0 = Relaxed, 1 = Acquire, 2 = Release, 3 = AcqRel, 4 = SeqCst.
use crate::x64::enc::*;
use pon_ir::{AtomicOp, Ty};

fn width(ty: Ty) -> Width {
    match ty.size() {
        1 => Width::B8,
        2 => Width::B16,
        4 => Width::B32,
        8 => Width::B64,
        _ => unreachable!("invalid atomic width"),
    }
}

/// Extends the low `ty.size()` bytes of `dst` into Pon's ABI representation.
fn extend_result(out: &mut Vec<u8>, ty: Ty, dst: u8) {
    match ty {
        Ty::I8 => movsx_rr8(out, false, dst, dst),
        Ty::I16 => movsx_rr16(out, false, dst, dst),
        Ty::U8 | Ty::Bool => movzx_rr8(out, dst, dst),
        Ty::U16 => movzx_rr16(out, dst, dst),
        Ty::U32 => mov_rr(out, false, dst, dst),
        _ => {}
    }
}

/// Loads `ty.size()` bytes from `[rdi]` into `dst` (zero-extended for 8/16/32).
fn load_zext(out: &mut Vec<u8>, ty: Ty, dst: u8) {
    let m = Mem::base(RDI, 0);
    match ty.size() {
        1 => movzx_rm8(out, dst, m),
        2 => movzx_rm16(out, dst, m),
        4 => mov_rm(out, false, dst, m),
        8 => mov_rm(out, true, dst, m),
        _ => unreachable!(),
    }
}

pub fn emit(out: &mut Vec<u8>, op: AtomicOp, ty: Ty, order: u64, _failure: u64) {
    use AtomicOp::*;
    if op == CompilerFence {
        if order == pon_ir::SPIN {
            out.extend([0xf3, 0x90]); // pause
        }
        return;
    }
    if op == Fence {
        // Under x86-64 TSO, Acquire / Release / AcqRel fences need no instruction;
        // only SeqCst (4) requires a full store-load barrier (`mfence`).
        if order == 4 {
            mfence(out);
        }
        return;
    }

    let w = width(ty);
    let x = w == Width::B64;
    let m = Mem::base(RDI, 0);

    match op {
        Load => {
            // Plain `mov` satisfies Relaxed, Acquire, and SeqCst loads under x86-64 TSO
            // (paired with `xchg` for SeqCst stores).
            match ty {
                Ty::I8 => movsx_rm8(out, false, RAX, m),
                Ty::I16 => movsx_rm16(out, false, RAX, m),
                Ty::U8 | Ty::Bool => movzx_rm8(out, RAX, m),
                Ty::U16 => movzx_rm16(out, RAX, m),
                Ty::I32 | Ty::U32 => mov_rm(out, false, RAX, m),
                Ty::I64 | Ty::U64 | Ty::Usize => mov_rm(out, true, RAX, m),
                _ => unreachable!(),
            }
            return;
        }
        Store => {
            if order == 4 {
                // SeqCst store: `xchg [rdi], rax` is implicitly locked and acts as a full barrier.
                mov_rr(out, x, RAX, RSI);
                xchg_mr(out, w, m, RAX);
            } else {
                // Relaxed / Release store: plain `mov` suffices under x86-64 TSO.
                match w {
                    Width::B8 => mov_mr8(out, m, RSI),
                    Width::B16 => mov_mr16(out, m, RSI),
                    Width::B32 => mov_mr(out, false, m, RSI),
                    Width::B64 => mov_mr(out, true, m, RSI),
                }
            }
            return;
        }
        Swap => {
            mov_rr(out, x, RAX, RSI);
            xchg_mr(out, w, m, RAX);
        }
        Add => {
            mov_rr(out, x, RAX, RSI);
            lock_xadd_mr(out, w, m, RAX);
        }
        Sub => {
            mov_rr(out, x, RAX, RSI);
            neg(out, x, RAX);
            lock_xadd_mr(out, w, m, RAX);
        }
        CompareExchange => {
            mov_rr(out, x, RAX, RSI);
            lock_cmpxchg_mr(out, w, m, RDX);
        }
        And | Nand | Or | Xor | Max | Min => {
            // `lock cmpxchg` retry loop: `rax` holds current (and on success, old) value,
            // `rcx` holds candidate new value. Failed `cmpxchg` reloads `[rdi]` into `rax`.
            load_zext(out, ty, RAX);
            let retry = out.len();
            match op {
                And => {
                    mov_rr(out, x, RCX, RAX);
                    alu_rr(out, Alu::And, x, RCX, RSI);
                }
                Nand => {
                    mov_rr(out, x, RCX, RAX);
                    alu_rr(out, Alu::And, x, RCX, RSI);
                    not(out, x, RCX);
                }
                Or => {
                    mov_rr(out, x, RCX, RAX);
                    alu_rr(out, Alu::Or, x, RCX, RSI);
                }
                Xor => {
                    mov_rr(out, x, RCX, RAX);
                    alu_rr(out, Alu::Xor, x, RCX, RSI);
                }
                Max | Min => {
                    // Compare `rax` (old, extended properly for signed/unsigned) vs `rsi` (operand).
                    mov_rr(out, x, RCX, RAX);
                    mov_rr(out, x, R11, RSI);
                    extend_result(out, ty, RCX);
                    extend_result(out, ty, R11);
                    alu_rr(out, Alu::Cmp, x, RCX, R11);
                    let cc = match (ty.is_signed(), op == Min) {
                        (true, true) => Cc::G,   // if old > operand, pick operand
                        (true, false) => Cc::L,  // if old < operand, pick operand
                        (false, true) => Cc::A,  // unsigned old > operand, pick operand
                        (false, false) => Cc::B, // unsigned old < operand, pick operand
                    };
                    cmovcc(out, cc, x, RCX, R11);
                }
                _ => unreachable!(),
            }
            lock_cmpxchg_mr(out, w, m, RCX);
            let j = jcc_rel8(out, Cc::NE, 0);
            patch_rel8(out, j, retry);
        }
        Fence | CompilerFence => unreachable!(),
    }
    extend_result(out, ty, RAX);
}
