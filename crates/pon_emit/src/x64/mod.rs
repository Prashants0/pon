//! x86-64 (System V AMD64) release backend for `pon_emit`.
//!
//! Shares `cfg`, `ra`, and `check` with ARM64 and reuses `pon_codegen::x64::{enc, atomic}`.
pub mod isel;
pub mod out;

use crate::ra::RegFile;
use pon_ir::{BinOp, BitOp, CmpOp, FloatOp, Ty};
use pon_ssa::{Func, Op, Value};

/// System V AMD64 integer argument registers: rdi, rsi, rdx, rcx, r8, r9.
pub const INT_ARG_REGS: [u32; 6] = [7, 6, 2, 1, 8, 9];

/// Encodes an incoming stack parameter (7th+ integer arg) in `Isel::params`.
pub const PARAM_STACK: u32 = 0x8000_0000;

/// Register file description for x86-64 System V AMD64.
///
/// Allocatable GPRs (12):
/// - Caller-saved (7): rax(0), rcx(1), rdx(2), rsi(6), rdi(7), r8(8), r9(9)
/// - Callee-saved (5): rbx(3), r12(12), r13(13), r14(14), r15(15)
/// - Reserved: rsp(4), rbp(5), scratch r10(10), r11(11)
///
/// Allocatable XMMs (14):
/// - Caller-saved (14): xmm0..xmm13 (xmm12..xmm13 also reserved when `is.expressions`)
/// - Callee-saved (0)
/// - Reserved scratch: xmm14, xmm15
pub struct X64Regs;

impl RegFile for X64Regs {
    const IS_X64: bool = true;
    const CALLER: [u32; 2] = [0x03C7, 0x3FFF];
    /// Light heap calls (`Malloc`/`Realloc`/`Free`) clobber only `rax(0)`, `rsi(6)`, `rdi(7)`,
    /// scratch `r10`/`r11`, and XMMs; they preserve `rcx(1)`, `rdx(2)`, `r8(8)`, `r9(9)`.
    const LIGHT: [u32; 2] = [0x00C1, 0x3FFF];
    const CALLEE: [u32; 2] = [0xF008, 0];
    const ORDER: [&'static [u8]; 2] = [
        &[8, 9, 7, 6, 2, 1, 0, 3, 12, 13, 14, 15],
        &[8, 9, 10, 11, 12, 13, 7, 6, 5, 4, 3, 2, 1, 0],
    ];
    const RANK: [[u8; 32]; 2] = [
        [
            6, 5, 4, 7, 31, 31, 3, 2, 0, 1, 31, 31, 8, 9, 10, 11,
            31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31,
        ],
        [
            13, 12, 11, 10, 9, 8, 7, 6, 0, 1, 2, 3, 4, 5, 31, 31,
            31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31,
        ],
    ];
    const PAIR_SAVE: bool = false;

    #[inline]
    fn first_in_order(class: usize, mask: u32) -> u8 {
        if class == 0 {
            let m = mask & 0x0300;
            if m != 0 { return m.trailing_zeros() as u8; }
            let m = mask & 0x00C0;
            if m != 0 { return (31 - m.leading_zeros()) as u8; }
            let m = mask & 0x0007;
            if m != 0 { return (31 - m.leading_zeros()) as u8; }
            mask.trailing_zeros() as u8
        } else {
            let m = mask & 0x3F00;
            if m != 0 { return m.trailing_zeros() as u8; }
            let m = mask & 0x00FF;
            if m != 0 { return (31 - m.leading_zeros()) as u8; }
            mask.trailing_zeros() as u8
        }
    }
}

/// x86-64 machine operation descriptors stored in `Isel::x64_ops` and referenced
/// by `Mi::enc` for `K::Op`.
#[derive(Clone, Copy, Debug)]
pub enum XOp {
    /// Integer Add/Sub/And/Or/Xor (`a`, `b`), optional overflow trap index into `Isel::traps`.
    IntBin { op: BinOp, ty: Ty, trap: Option<u32> },
    /// Integer Add/Sub/And/Or/Xor with 32-bit immediate (`a`, `imm`).
    IntBinImm { op: BinOp, ty: Ty, imm: i32, trap: Option<u32> },
    /// Integer Multiply (`a`, `b`), optional overflow trap index.
    /// Clobbers RAX|RDX for 8/16-bit or unsigned trapped 32/64-bit.
    Mul { ty: Ty, trap: Option<u32> },
    /// 3-operand Integer Multiply by 32-bit immediate (`a`, `imm`), 32/64-bit non-trapping or signed trapping.
    MulImm { ty: Ty, imm: i32, trap: Option<u32> },
    /// Integer Div/Rem (`a`, `b`). `traps = Some((zero_trap, ovf_trap))` when checked.
    /// Always clobbers RAX|RDX.
    DivRem { is_rem: bool, ty: Ty, traps: Option<(u32, u32)> },
    /// Upper half of double-width product (`a`, `b`). Always clobbers RAX|RDX.
    MulHi { ty: Ty },
    /// Shift by constant count (`a`, `count`). No RCX clobber.
    ShiftImm { op: BinOp, ty: Ty, count: u8 },
    /// Shift by variable count (`a`, `b`), optional shift-overflow trap. Clobbers RCX.
    ShiftVar { op: BinOp, ty: Ty, trap: Option<u32> },
    /// Rotate by constant count (`a`, `count`). No RCX clobber.
    RotateImm { left: bool, ty: Ty, count: u8 },
    /// Rotate by variable count (`a`, `b`). Clobbers RCX.
    RotateVar { left: bool, ty: Ty },
    /// Integer comparison (`a`, `b`) -> Bool (`0` or `1`). With a nonzero `Mi::n` only the low byte
    /// of the result counts, here and in `IntCmpImm`.
    IntCmp { op: CmpOp, ty: Ty },
    /// Integer comparison against 32-bit immediate (`a`, `imm`) -> Bool (`0` or `1`).
    IntCmpImm { op: CmpOp, ty: Ty, imm: i32 },
    /// Float Add/Sub/Mul/Div (`a`, `b`).
    FpBin { op: BinOp, single: bool },
    /// Add/Sub/Mul/Div on every number of two vectors (`a`, `b`).
    VecBin { op: BinOp, ty: Ty },
    /// The negative or the square root of every number of a vector (`a`).
    VecNeg { ty: Ty },
    VecSqrt { ty: Ty },
    /// `a` and `b` side by side, as `ty`.
    Join { ty: Ty },
    /// `a` and the f64 at `at` side by side.
    JoinMem { at: MemAt },
    /// One half of a vector (`a`), as `ty`.
    Half { ty: Ty, high: bool },
    /// Float comparison (`a`, `b`) -> Bool (`0` or `1`), NaN-safe via `ucomisd`/`ucomiss`.
    FpCmp { op: CmpOp, single: bool },
    /// Bitwise NOT (`a`), or logical NOT for Bool.
    Not { ty: Ty },
    /// Integer or float negation (`a`), optional overflow trap for signed ints.
    Neg { ty: Ty, trap: Option<u32> },
    /// Cast `from` -> `to` (`a`).
    Cast { from: Ty, to: Ty },
    /// The bits of `a` in the other kind of register; `to_float`: from a number to a decimal. `wide`: 64 of them.
    Bits { to_float: bool, wide: bool },
    /// `cond` (`c`) ? `a` : `b`.
    Select { ty: Ty },
    /// Fused `(a <op> b) ? a : b` (`min`/`max` pattern) via `cmp` + `cmovcc`.
    SelectCmp { op: CmpOp, cmp_ty: Ty },
    /// Fused `(c <op> imm) ? a : b` via `cmp` + `cmovcc`.
    SelectCmpImm { op: CmpOp, cmp_ty: Ty, imm: i32 },
    /// Unary float op (`Sqrt` or `Abs`; rounding ops are lowered as `K::Call`).
    FloatUnary { op: FloatOp, single: bool },
    /// Unary integer bit op (`LeadingZeros`, `TrailingZeros`, `CountOnes`, `SwapBytes`, `ReverseBits`).
    /// `CountOnes` and `ReverseBits` clobber RAX.
    Bit { op: BitOp, ty: Ty },
    /// Load `ty` from `[a + off]`.
    Load { ty: Ty, off: i32 },
    /// Load `ty` from `[a + b*(1<<scale) + off]` (`scale in 0..=3`).
    LoadIdx { ty: Ty, scale: u8, off: i32 },
    /// Load `ty` from stack slot `[rbp + slot_off + a*(1<<scale) + off]`.
    LoadSlotIdx { ty: Ty, slot: u32, scale: u8, off: i32 },
    /// Store `ty` value `c` to `[a + off]`.
    Store { ty: Ty, off: i32 },
    /// Store `ty` value `c` to `[a + b*(1<<scale) + off]`.
    StoreIdx { ty: Ty, scale: u8, off: i32 },
    /// Store `ty` value `c` to stack slot `[rbp + slot_off + a*(1<<scale) + off]`.
    StoreSlotIdx { ty: Ty, slot: u32, scale: u8, off: i32 },
    /// Store 32-bit immediate to `[a + off]`.
    StoreImm { ty: Ty, off: i32, imm: i32 },
    /// Store 32-bit immediate to `[a + b*(1<<scale) + off]`.
    StoreIdxImm { ty: Ty, scale: u8, off: i32, imm: i32 },
    /// Store 32-bit immediate to stack slot `[rbp + slot_off + off]`.
    StoreSlotImm { ty: Ty, slot: u32, off: i32, imm: i32 },
    /// 3-address `lea rd, [a + b*(1<<scale) + off]` (`scale in 0..=3`).
    LeaIdx { scale: u8, off: i32 },
    /// 3-address `lea rd, [rbp + slot_off + a*(1<<scale) + off]` (`scale in 0..=3`).
    LeaSlotIdx { slot: u32, scale: u8, off: i32 },
    /// Fused `K::Branch` integer compare (`a <op> b`).
    BranchCmp { op: CmpOp, ty: Ty },
    /// Fused `K::Branch` integer compare against 32-bit immediate (`a <op> imm`).
    BranchCmpImm { op: CmpOp, ty: Ty, imm: i32 },
    /// Fused `K::Branch` bit test (`(a & imm) != 0` unless `invert`).
    BranchTest { ty: Ty, imm: i32, invert: bool },
    /// Fused `K::Branch` boolean AND (`(a & b) != 0` unless `invert`).
    BranchAnd { invert: bool },
    /// Fused `K::Branch` float compare (`a <op> b`), NaN-safe via `ucomisd`/`ucomiss`.
    BranchFpCmp { op: CmpOp, single: bool },
    /// Integer Add/Sub/Mul/And/Or/Xor of `a` and 32 or 64 bits in memory (`b`, `c` belong to `at`).
    BinMem { op: BinOp, ty: Ty, at: MemAt, trap: Option<u32> },
    /// Float Add/Sub/Mul/Div of `a` and a float in memory.
    FpBinMem { op: BinOp, single: bool, at: MemAt },
    /// `K::Branch`: integer compare of `a` with memory.
    BranchCmpMem { op: CmpOp, ty: Ty, at: MemAt },
    /// `K::Branch`: integer compare of memory with an immediate; `a` is NONE.
    BranchCmpMemImm { op: CmpOp, ty: Ty, imm: i32, at: MemAt },
    /// `K::Branch`: float compare (Eq, Ne, Gt, Ge) of `a` with memory.
    BranchFpCmpMem { op: CmpOp, single: bool, at: MemAt },
    /// Addressing metadata for `K::Packet` (`Op::Packet` / `Op::Vector`).
    Packet(PacketAddr),
    /// `K::Packet` for eight widening sums (`U32` to 64 bits) of the 128 bytes from this address on, or
    /// for how many of the eight numbers from there on are so.
    Sums(PacketAddr),
}

impl XOp {
    /// Does it lead to code that panics?
    pub fn panics(&self) -> bool {
        match *self {
            XOp::IntBin { trap, .. } | XOp::IntBinImm { trap, .. } | XOp::Mul { trap, .. } | XOp::MulImm { trap, .. }
            | XOp::ShiftVar { trap, .. } | XOp::Neg { trap, .. } | XOp::BinMem { trap, .. } => trap.is_some(),
            XOp::DivRem { traps, .. } => traps.is_some(),
            _ => false,
        }
    }
}

/// The place of an operand in memory: `[b + c*(1<<scale) + off]`, where the address of the stack
/// slot takes the place of `b` if `slot` is not NONE. `c` is NONE without an index.
#[derive(Clone, Copy, Debug)]
pub struct MemAt { pub slot: u32, pub scale: u8, pub off: i32 }

/// Folded SIB / slot addressing metadata for `K::Packet` (`Op::Packet` and `Op::Vector`).
#[derive(Clone, Copy, Debug)]
pub enum PacketAddr {
    /// Plain base pointers in `m.a`, `m.b`, `m.c`.
    Plain,
    /// `Op::Packet`: `a` is `[rbp + slot_off + m.a*(1<<scale) + disp]`; optional scalar in `m.b`.
    PktSlotIdx { slot: u32, scale: u8, disp: i32 },
    /// `Op::Packet`: `a` is `[m.a + m.c*(1<<scale) + disp]`; optional scalar in `m.b`.
    PktBaseIdx { scale: u8, disp: i32 },
    /// `Op::Vector`: `a` is `[rbp + slot_a + m.a*(1<<scale) + disp_a]`, optional `b` is
    /// `[rbp + slot_b + m.a*(1<<scale) + disp_b]` (when `slot_b != NONE`), optional scalars in `m.b`/`m.c`.
    VecSlotIdx { slot_a: u32, disp_a: i32, slot_b: u32, disp_b: i32, scale: u8 },
    /// `Op::Vector`: `a` is `[m.a + m.c*(1<<scale) + disp_a]`, optional `b` is
    /// `[m.b + m.c*(1<<scale) + disp_b]` (when `b_is_ptr`); index is in `m.c`.
    VecBaseIdx { disp_a: i32, disp_b: i32, b_is_ptr: bool, scale: u8 },
}

/// Whether `v` becomes a call on x86-64 v1 (adds libm rounding and FMA over ARM64).
#[allow(dead_code)]
pub fn is_call_x64(f: &Func, v: Value) -> bool {
    if crate::isel::is_call(f, v) {
        return true;
    }
    matches!(
        f.node(v).op,
        Op::Fma { .. }
            | Op::Float { op: FloatOp::Floor | FloatOp::Ceil | FloatOp::Trunc | FloatOp::Round, .. }
    )
}

#[cfg(test)]
mod tests {
    use crate::emit_limited_for;
    use pon_ir::Platform;
    use pon_opt::{Options, optimize};

    #[test]
    fn x64_symbolic_regalloc_check_on_test_programs() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/programs");
        let mut checked_fns = 0usize;
        for entry in std::fs::read_dir(dir).unwrap() {
            let src = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            let items = pon_front::scan(&src).unwrap_or_else(|e| panic!("{e:?}"));
            let mut sigs = pon_front::Sigs::new();
            for item in &items {
                let s = sigs.intern(&item.name);
                sigs.set(s, Some(item.sig.clone()));
            }
            let mut ir: Vec<_> = items
                .iter()
                .filter(|i| i.is_fn())
                .map(|i| pon_front::lower_fn(&src[i.start as usize..i.end as usize], i, &sigs).unwrap().ir)
                .collect();
            pon_front::complete(&mut ir, &sigs);
            for f in &ir {
                for checks in [false, true] {
                    let opt = optimize(
                        f,
                        &|s| ir.iter().find(|g| g.sym == s),
                        Options { overflow_checks: checks, ..Options::default() },
                    );
                    for force in [0, 1, 2] {
                        let c = emit_limited_for(&opt.func, Platform::LinuxX64, force)
                            .unwrap_or_else(|e| panic!("regalloc check failed (force={force}): {e}"));
                        if force == 0 {
                            assert_eq!(c, crate::emit_for(&opt.func, Platform::LinuxX64));
                        }
                    }
                    checked_fns += 1;
                }
            }
        }
        assert!(checked_fns > 0);
    }
}
