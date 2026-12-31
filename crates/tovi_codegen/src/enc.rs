//! ARM64 instruction encodings. `x` selects the 64-bit form where both exist.
//! Checked against the system assembler by the tests below.

pub const FP: u32 = 29;
pub const LR: u32 = 30;
/// Register 31 is the zero register or sp, depending on the instruction.
pub const ZR: u32 = 31;
pub const SP: u32 = 31;

// Condition codes. Flipping bit 0 inverts a condition.
pub const EQ: u32 = 0;
pub const NE: u32 = 1;
pub const HS: u32 = 2;
pub const LO: u32 = 3;
pub const MI: u32 = 4;
pub const VS: u32 = 6;
pub const HI: u32 = 8;
pub const LS: u32 = 9;
pub const GE: u32 = 10;
pub const LT: u32 = 11;
pub const GT: u32 = 12;
pub const LE: u32 = 13;

// Shift kinds of shifted-register operands.
pub const LSL: u32 = 0;
pub const LSR: u32 = 1;
pub const ASR: u32 = 2;
pub const ROR: u32 = 3;

pub const RET: u32 = 0xD65F_03C0;
pub const B: u32 = 0x1400_0000;
pub const BL: u32 = 0x9400_0000;
pub const BLR: u32 = 0xD63F_0000;
pub const fn brk(n: u32) -> u32 { 0xD420_0000 | n << 5 }

const fn sf(x: bool) -> u32 { (x as u32) << 31 }
const fn rrr(op: u32, x: bool, d: u32, n: u32, m: u32) -> u32 { op | sf(x) | m << 16 | n << 5 | d }

/// `imm` is a 12-bit value, optionally with bit 12 meaning "shifted left by 12"; see `arith_imm`.
const fn ri(op: u32, x: bool, d: u32, n: u32, imm: u32) -> u32 { op | sf(x) | imm << 10 | n << 5 | d }
pub const fn add_imm(x: bool, d: u32, n: u32, imm: u32) -> u32 { ri(0x1100_0000, x, d, n, imm) }
pub const fn adds_imm(x: bool, d: u32, n: u32, imm: u32) -> u32 { ri(0x3100_0000, x, d, n, imm) }
pub const fn sub_imm(x: bool, d: u32, n: u32, imm: u32) -> u32 { ri(0x5100_0000, x, d, n, imm) }
pub const fn subs_imm(x: bool, d: u32, n: u32, imm: u32) -> u32 { ri(0x7100_0000, x, d, n, imm) }

/// Encodes an add/sub immediate, if it has a form.
pub const fn arith_imm(v: u64) -> Option<u32> {
    if v < 4096 {
        Some(v as u32)
    } else if v & 0xFFF == 0 && v < 1 << 24 {
        Some((v >> 12) as u32 | 1 << 12)
    } else {
        None
    }
}

pub const fn add_reg(x: bool, d: u32, n: u32, m: u32) -> u32 { rrr(ADD, x, d, n, m) }
pub const fn adc(x: bool, d: u32, n: u32, m: u32) -> u32 { rrr(0x1A00_0000, x, d, n, m) }

// Opcodes for `shifted`.
pub const ADD: u32 = 0x0B00_0000;
pub const ADDS: u32 = 0x2B00_0000;
pub const SUB: u32 = 0x4B00_0000;
pub const SUBS: u32 = 0x6B00_0000;
pub const AND: u32 = 0x0A00_0000;
pub const ORR: u32 = 0x2A00_0000;
pub const EOR: u32 = 0x4A00_0000;
pub const ORN: u32 = 0x2A20_0000;
pub const fn shifted(op: u32, x: bool, d: u32, n: u32, m: u32, kind: u32, amount: u32) -> u32 {
    rrr(op, x, d, n, m) | kind << 22 | amount << 10
}

/// Turns one of the AND/ORR/EOR opcodes above into its immediate form.
pub const fn logic_imm(op: u32, x: bool, d: u32, n: u32, field: u32) -> u32 {
    (op & 0x6000_0000) | 0x1200_0000 | sf(x) | field << 10 | n << 5 | d
}

/// Encodes a logical immediate as N:immr:imms, if it has a form.
pub fn bitmask(v: u64, x: bool) -> Option<u32> {
    let v = if x { v } else { (v & 0xFFFF_FFFF) | v << 32 };
    if v == 0 || v == !0 {
        return None;
    }
    let mut size = 64;
    while size > 2 {
        let half = size / 2;
        let mask = (1u64 << half) - 1;
        if v & mask != v >> half & mask {
            break;
        }
        size = half;
    }
    let mask = !0u64 >> (64 - size);
    let e = v & mask;
    let ones = e.count_ones();
    // `start` is the position of the lowest bit of the cyclic run of ones.
    let run = e >> e.trailing_zeros();
    let start = if run & (run + 1) == 0 {
        e.trailing_zeros()
    } else {
        let z = !e & mask;
        let run = z >> z.trailing_zeros();
        if run & (run + 1) != 0 {
            return None;
        }
        z.trailing_zeros() + (size - ones)
    };
    let immr = (size - start % size) % size;
    let imms = ((!(size - 1) << 1) | (ones - 1)) & 0x3F;
    Some(((size == 64) as u32) << 12 | immr << 6 | imms)
}

pub const fn mov(d: u32, m: u32) -> u32 { rrr(ORR, true, d, ZR, m) }
/// Copies the low half and clears the high half.
pub const fn mov_w(d: u32, m: u32) -> u32 { rrr(ORR, false, d, ZR, m) }
pub const fn movz(x: bool, d: u32, imm16: u32, hw: u32) -> u32 { 0x5280_0000 | sf(x) | hw << 21 | imm16 << 5 | d }
pub const fn movn(x: bool, d: u32, imm16: u32, hw: u32) -> u32 { 0x1280_0000 | sf(x) | hw << 21 | imm16 << 5 | d }
pub const fn movk(x: bool, d: u32, imm16: u32, hw: u32) -> u32 { 0x7280_0000 | sf(x) | hw << 21 | imm16 << 5 | d }

/// d = a + n * m
pub const fn madd(x: bool, d: u32, n: u32, m: u32, a: u32) -> u32 { rrr(0x1B00_0000, x, d, n, m) | a << 10 }
/// d = a - n * m
pub const fn msub(x: bool, d: u32, n: u32, m: u32, a: u32) -> u32 { rrr(0x1B00_8000, x, d, n, m) | a << 10 }
pub const fn smull(d: u32, n: u32, m: u32) -> u32 { rrr(0x9B20_7C00, true, d, n, m) }
pub const fn umull(d: u32, n: u32, m: u32) -> u32 { rrr(0x9BA0_7C00, true, d, n, m) }
pub const fn smulh(d: u32, n: u32, m: u32) -> u32 { rrr(0x9B40_7C00, true, d, n, m) }
pub const fn umulh(d: u32, n: u32, m: u32) -> u32 { rrr(0x9BC0_7C00, true, d, n, m) }
pub const fn sdiv(x: bool, d: u32, n: u32, m: u32) -> u32 { rrr(0x1AC0_0C00, x, d, n, m) }
pub const fn udiv(x: bool, d: u32, n: u32, m: u32) -> u32 { rrr(0x1AC0_0800, x, d, n, m) }
/// Shift by register, amount taken modulo the width.
pub const fn shift_reg(kind: u32, x: bool, d: u32, n: u32, m: u32) -> u32 { rrr(0x1AC0_2000 | kind << 10, x, d, n, m) }
/// Rotate right by a constant below the width (`extr rd, rn, rn, #by`).
pub const fn ror_imm(x: bool, d: u32, n: u32, by: u32) -> u32 {
    0x1380_0000 | sf(x) | (x as u32) << 22 | n << 16 | by << 10 | n << 5 | d
}
pub const fn clz(x: bool, d: u32, n: u32) -> u32 { 0x5AC0_1000 | sf(x) | n << 5 | d }
pub const fn rbit(x: bool, d: u32, n: u32) -> u32 { 0x5AC0_0000 | sf(x) | n << 5 | d }
pub const fn rev(x: bool, d: u32, n: u32) -> u32 { (if x { 0xDAC0_0C00 } else { 0x5AC0_0800 }) | n << 5 | d }
pub const fn rev16(x: bool, d: u32, n: u32) -> u32 { 0x5AC0_0400 | sf(x) | n << 5 | d }
/// Shift by a constant below the width.
pub const fn shift_imm(kind: u32, x: bool, d: u32, n: u32, by: u32) -> u32 {
    let bits = if x { 64 } else { 32 };
    let op = if kind == ASR { 0x1300_0000 } else { 0x5300_0000 } | sf(x) | (x as u32) << 22;
    let (immr, imms) = if kind == LSL { ((bits - by) % bits, bits - 1 - by) } else { (by, bits - 1) };
    op | immr << 16 | imms << 10 | n << 5 | d
}
pub const fn sxtw(d: u32, n: u32) -> u32 { 0x9340_7C00 | n << 5 | d }

/// cmp xn, wm, sxtw
pub const fn cmp_sxtw(n: u32, m: u32) -> u32 { 0xEB20_C01F | m << 16 | n << 5 }
pub const fn cset(d: u32, cond: u32) -> u32 { 0x1A9F_07E0 | (cond ^ 1) << 12 | d }
pub const fn csel(x: bool, d: u32, n: u32, m: u32, cond: u32) -> u32 { rrr(0x1A80_0000, x, d, n, m) | cond << 12 }
/// d = cond ? n : -m
pub const fn csneg(x: bool, d: u32, n: u32, m: u32, cond: u32) -> u32 { rrr(0x5A80_0400, x, d, n, m) | cond << 12 }
/// If `cond`, compare n with imm5; otherwise clear all flags.
pub const fn ccmp_imm(x: bool, n: u32, imm5: u32, cond: u32) -> u32 {
    0x7A40_0800 | sf(x) | imm5 << 16 | cond << 12 | n << 5
}

pub const fn b_cond(cond: u32) -> u32 { 0x5400_0000 | cond }
pub const fn cbz(x: bool, n: u32) -> u32 { 0x3400_0000 | sf(x) | n }
pub const fn cbnz(x: bool, n: u32) -> u32 { 0x3500_0000 | sf(x) | n }
pub const fn adrp(d: u32) -> u32 { 0x9000_0000 | d }
/// xd = the address so many words from here, which are to be added in bits 5 to 23.
pub const fn adr(d: u32) -> u32 { 0x1000_0000 | d }
pub const fn br(n: u32) -> u32 { 0xD61F_0000 | n << 5 }
/// xt = the signed 16 bits at xn + wm * 2.
pub const fn ldrsh_index(t: u32, n: u32, m: u32) -> u32 { 0x78A0_5800 | m << 16 | n << 5 | t }
/// xt = the signed 32 bits at xn + wm * 4.
pub const fn ldrsw_index(t: u32, n: u32, m: u32) -> u32 { 0xB8A0_5800 | m << 16 | n << 5 | t }

/// `slot` counts 8-byte words and is below 4096.
pub const fn ldr_x(t: u32, n: u32, slot: u32) -> u32 { 0xF940_0000 | slot << 10 | n << 5 | t }
pub const fn str_x(t: u32, n: u32, slot: u32) -> u32 { 0xF900_0000 | slot << 10 | n << 5 | t }
pub const fn ldr_w(t: u32, n: u32, slot4: u32) -> u32 { 0xB940_0000 | slot4 << 10 | n << 5 | t }
/// ldr xt, [xn, xm]
pub const fn ldr_xr(t: u32, n: u32, m: u32) -> u32 { 0xF860_6800 | m << 16 | n << 5 | t }
pub const fn str_xr(t: u32, n: u32, m: u32) -> u32 { 0xF820_6800 | m << 16 | n << 5 | t }
const fn pair(op: u32, a: u32, b: u32, n: u32, bytes: i32) -> u32 {
    op | (bytes / 8 & 0x7F) as u32 * (1 << 15) | b << 10 | n << 5 | a
}
pub const fn stp(a: u32, b: u32, n: u32, bytes: i32) -> u32 { pair(0xA900_0000, a, b, n, bytes) }
pub const fn ldp(a: u32, b: u32, n: u32, bytes: i32) -> u32 { pair(0xA940_0000, a, b, n, bytes) }
pub const fn stp_pre(a: u32, b: u32, n: u32, bytes: i32) -> u32 { pair(0xA980_0000, a, b, n, bytes) }
pub const fn ldp_post(a: u32, b: u32, n: u32, bytes: i32) -> u32 { pair(0xA8C0_0000, a, b, n, bytes) }
/// add sp, sp, xm
pub const fn add_sp(m: u32) -> u32 { 0x8B20_63FF | m << 16 }
/// sub sp, sp, xm
pub const fn sub_sp(m: u32) -> u32 { 0xCB20_63FF | m << 16 }

/// Sign- or zero-extends the low 8 or 16 bits of a register to 32 bits; the
/// upper half becomes zero.
pub const fn ext(signed: bool, bits: u32, d: u32, n: u32) -> u32 {
    (if signed { 0x1300_0000 } else { 0x5300_0000 }) | (bits - 1) << 10 | n << 5 | d
}
/// cmp wn, wm, then the same extension: "equal" if n = m fits in that type.
pub const fn cmp_ext(signed: bool, bits: u32, n: u32, m: u32) -> u32 {
    0x6B20_001F | m << 16 | (signed as u32) << 15 | (bits >> 4) << 13 | n << 5
}
/// add xd, xn, xm, lsl #by, where n may be sp and by is at most 4.
pub const fn add_ext(d: u32, n: u32, m: u32, by: u32) -> u32 { 0x8B20_6000 | m << 16 | by << 10 | n << 5 | d }

// ---------------------------------------------------------------- Memory of any type

/// What a load or store moves. Size, direction and register file; the
/// addressing forms below take it as their first argument. Loads of less than
/// 64 bits clear the rest of the register, after extending to 32 bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mem { bits: u32, pub log2: u32 }
impl Mem {
    pub const fn int(log2: u32, signed: bool, load: bool) -> Mem {
        let opc = if !load { 0 } else if signed && log2 < 2 { 3 } else { 1 };
        Mem { bits: log2 << 30 | opc << 22, log2 }
    }
    /// 1 to 16 bytes in a vector register.
    pub const fn float(log2: u32, load: bool) -> Mem {
        Mem { bits: (log2 & 3) << 30 | 1 << 26 | (load as u32 | log2 >> 2 << 1) << 22, log2 }
    }
}
/// [xn, #off]. None if the offset has no form.
pub const fn mem_imm(m: Mem, t: u32, n: u32, off: i64) -> Option<u32> {
    if off >= 0 && off & ((1 << m.log2) - 1) == 0 && off >> m.log2 < 4096 {
        Some(0x3900_0000 | m.bits | ((off >> m.log2) as u32) << 10 | n << 5 | t)
    } else if off >= -256 && off < 256 {
        Some(0x3800_0000 | m.bits | (off as u32 & 0x1FF) << 12 | n << 5 | t)
    } else {
        None
    }
}
/// [xn], and then xn += off, from -256 to 255.
pub const fn mem_post(m: Mem, t: u32, n: u32, off: i64) -> u32 {
    0x3800_0400 | m.bits | (off as u32 & 0x1FF) << 12 | n << 5 | t
}
/// [xn, xm], with xm shifted left by the size if `scaled`.
pub const fn mem_reg(m: Mem, t: u32, n: u32, x: u32, scaled: bool) -> u32 {
    0x3820_6800 | m.bits | x << 16 | (scaled as u32) << 12 | n << 5 | t
}

// ---------------------------------------------------------------- Floating point, all f64

pub const fn stp_d(a: u32, b: u32, n: u32, bytes: i32) -> u32 { pair(0x6D00_0000, a, b, n, bytes) }
pub const fn ldp_d(a: u32, b: u32, n: u32, bytes: i32) -> u32 { pair(0x6D40_0000, a, b, n, bytes) }
pub const fn stp_d_pre(a: u32, b: u32, n: u32, bytes: i32) -> u32 { pair(0x6D80_0000, a, b, n, bytes) }
pub const fn ldp_d_post(a: u32, b: u32, n: u32, bytes: i32) -> u32 { pair(0x6CC0_0000, a, b, n, bytes) }
/// `bytes` is a multiple of 16.
pub const fn stp_q(a: u32, b: u32, n: u32, bytes: i32) -> u32 { pair(0xAD00_0000, a, b, n, bytes / 2) }
pub const fn ldp_q(a: u32, b: u32, n: u32, bytes: i32) -> u32 { pair(0xAD40_0000, a, b, n, bytes / 2) }

// Opcodes for `fp3`: d = n op m.
pub const FADD: u32 = 0x1E60_2800;
pub const FSUB: u32 = 0x1E60_3800;
pub const FMUL: u32 = 0x1E60_0800;
pub const FDIV: u32 = 0x1E60_1800;
pub const fn fp3(op: u32, d: u32, n: u32, m: u32) -> u32 { op | m << 16 | n << 5 | d }
/// Fused multiply-add: `d = n * m + a` (double; pass through `fp_s` for single).
pub const fn fmadd(d: u32, n: u32, m: u32, a: u32) -> u32 { 0x1F40_0000 | m << 16 | a << 10 | n << 5 | d }
// Opcodes for `fp2`: d = op n.
pub const FMOV: u32 = 0x1E60_4000;
pub const FABS: u32 = 0x1E60_C000;
pub const FNEG: u32 = 0x1E61_4000;
pub const FSQRT: u32 = 0x1E61_C000;
/// Round up, down, toward zero, and to nearest with halves away from zero.
pub const FRINTP: u32 = 0x1E64_C000;
pub const FRINTM: u32 = 0x1E65_4000;
pub const FRINTZ: u32 = 0x1E65_C000;
pub const FRINTA: u32 = 0x1E66_4000;
pub const fn fp2(op: u32, d: u32, n: u32) -> u32 { op | n << 5 | d }
/// After these, MI, LS, GT, GE and EQ mean <, <=, >, >= and ==, and are false
/// with a NaN. Flipping bit 0 is still the exact opposite, true with a NaN.
pub const fn fcmp(n: u32, m: u32) -> u32 { 0x1E60_2000 | m << 16 | n << 5 }
pub const fn fcmp_zero(n: u32) -> u32 { 0x1E60_2008 | n << 5 }
/// Clears the double-precision bit (bit 22) for single-precision `s` instructions.
pub const fn fp_s(op: u32, single: bool) -> u32 { if single { op & !(1 << 22) } else { op } }
/// Float width conversion: `fcvt dd, sn` and `fcvt sd, dn`.
pub const fn fcvt_d_s(d: u32, n: u32) -> u32 { 0x1E22_C000 | n << 5 | d }
pub const fn fcvt_s_d(d: u32, n: u32) -> u32 { 0x1E62_4000 | n << 5 | d }
/// Copies bits between register files.
pub const fn fmov_dx(d: u32, n: u32) -> u32 { 0x9E67_0000 | n << 5 | d }
pub const fn fmov_xd(d: u32, n: u32) -> u32 { 0x9E66_0000 | n << 5 | d }
pub const fn fmov_sw(d: u32, n: u32) -> u32 { 0x1E27_0000 | n << 5 | d }
pub const fn fmov_ws(d: u32, n: u32) -> u32 { 0x1E26_0000 | n << 5 | d }
/// Population count per byte (`cnt vd.8b, vn.8b`) and sum across 8 bytes (`addv bd, vn.8b`).
pub const fn cnt_8b(d: u32, n: u32) -> u32 { 0x0E20_5800 | n << 5 | d }
pub const fn addv_8b(d: u32, n: u32) -> u32 { 0x0E31_B800 | n << 5 | d }
/// Integer to f64.
pub const fn cvt_to_f(signed: bool, x: bool, d: u32, n: u32) -> u32 {
    (if signed { 0x1E62_0000 } else { 0x1E63_0000 }) | sf(x) | n << 5 | d
}
/// d = n * 2^scale, rounded toward zero and saturated to an integer of 32 or
/// 64 bits; NaN gives 0. `scale` is below the width.
pub const fn cvt_from_f(signed: bool, x: bool, d: u32, n: u32, scale: u32) -> u32 {
    let sign = if signed { 0 } else { 1 << 16 };
    let form = if scale == 0 { 0x1E78_0000 } else { 0x1E58_0000 | (64 - scale) << 10 };
    form | sign | sf(x) | n << 5 | d
}
/// Loads a constant, given as its bits. May overwrite `scratch`.
pub fn fmov_imm(code: &mut Vec<u32>, d: u32, v: u64, scratch: u32) {
    let exponent = v >> 54 & 0x1FF;
    if v == 0 {
        code.push(0x2F00_E400 | d); // movi
    } else if v << 16 == 0 && (exponent == 0x100 || exponent == 0x0FF) {
        let imm8 = (v >> 56 & 0x80 | (exponent & 1) << 6 | v >> 48 & 0x3F) as u32;
        code.push(0x1E60_1000 | imm8 << 13 | d);
    } else {
        mov_imm(code, scratch, v);
        code.push(fmov_dx(d, scratch));
    }
}

/// Appends the shortest sequence found for loading a constant.
pub fn mov_imm(code: &mut Vec<u32>, d: u32, v: u64) {
    if v < 0x1_0000 {
        code.push(movz(false, d, v as u32, 0));
        return;
    }
    let x = v >> 32 != 0;
    let halves = if x { 4 } else { 2 };
    let half = |i: u32| (v >> (16 * i)) as u32 & 0xFFFF;
    let zeros = (0..halves).filter(|&i| half(i) == 0).count() as u32;
    let ones = (0..halves).filter(|&i| half(i) == 0xFFFF).count() as u32;
    if zeros.max(ones) + 1 < halves
        && let Some(field) = bitmask(v, x)
    {
        code.push(logic_imm(ORR, x, d, ZR, field));
        return;
    }
    let (skip, flip) = if ones > zeros { (0xFFFF, 0xFFFF) } else { (0, 0) };
    let mut first = true;
    for i in 0..halves {
        let h = half(i);
        if h == skip {
            continue;
        }
        code.push(match (first, flip) {
            (true, 0) => movz(x, d, h, i),
            (true, _) => movn(x, d, h ^ flip, i),
            _ => movk(x, d, h, i),
        });
        first = false;
    }
    if first {
        code.push(movn(x, d, 0, 0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// Assembles `text` and returns the instruction words.
    #[cfg(target_arch = "aarch64")]
    fn assemble(text: &str) -> Vec<u32> {
        let dir = std::env::temp_dir().join(format!("tovi-enc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (src, obj) = (dir.join("t.s"), dir.join("t.o"));
        std::fs::write(&src, text).unwrap();
        let mut cmd = Command::new("as");
        if cfg!(target_os = "macos") { cmd.args(["-arch", "arm64"]); }
        let out = cmd.arg("-o").arg(&obj).arg(&src).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let mut words = vec![];
        if cfg!(target_os = "macos") {
            let dump = Command::new("otool").args(["-t", "-X"]).arg(&obj).output().unwrap();
            for line in String::from_utf8(dump.stdout).unwrap().lines() {
                words.extend(line.split_whitespace().skip(1).map(|w| u32::from_str_radix(w, 16).unwrap()));
            }
        } else {
            let dump = Command::new("objdump").args(["-d"]).arg(&obj).output().unwrap();
            for line in String::from_utf8(dump.stdout).unwrap().lines() {
                let mut parts = line.split_whitespace();
                if parts.next().is_some_and(|a| a.ends_with(':'))
                    && let Some(hex) = parts.next()
                    && hex.len() == 8
                    && let Ok(w) = u32::from_str_radix(hex, 16)
                {
                    words.push(w);
                }
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
        words
    }

    #[cfg(target_arch = "aarch64")]
    #[test]
    fn matches_the_system_assembler() {
        let mut cases: Vec<(u32, String)> = vec![];
        let mut add = |word, text: &str| cases.push((word, text.to_string()));
        add(RET, "ret");
        add(brk(1), "brk #1");
        add(B | 2, "b .+8");
        add(BL | 2, "bl .+8");
        add(BLR | 8 << 5, "blr x8");
        for (cond, name) in [
            (EQ, "eq"), (NE, "ne"), (HS, "hs"), (LO, "lo"), (MI, "mi"), (VS, "vs"),
            (HI, "hi"), (LS, "ls"), (GE, "ge"), (LT, "lt"), (GT, "gt"), (LE, "le"),
        ] {
            add(b_cond(cond) | 3 << 5, &format!("b.{name} .+12"));
            add(cset(9, cond), &format!("cset w9, {name}"));
        }
        for x in [false, true] {
            let r = if x { "x" } else { "w" };
            let zr = if x { "xzr" } else { "wzr" };
            for (f, name) in [
                (add_imm as fn(bool, u32, u32, u32) -> u32, "add"),
                (adds_imm, "adds"), (sub_imm, "sub"), (subs_imm, "subs"),
            ] {
                for v in [0u64, 1, 4095, 4096, 0xFFF000] {
                    add(f(x, 3, 12, arith_imm(v).unwrap()), &format!("{name} {r}3, {r}12, #{v}"));
                }
            }
            for (op, name) in [
                (ADD, "add"), (ADDS, "adds"), (SUB, "sub"), (SUBS, "subs"),
                (AND, "and"), (ORR, "orr"), (EOR, "eor"), (ORN, "orn"),
            ] {
                add(shifted(op, x, 1, 20, 9, LSL, 0), &format!("{name} {r}1, {r}20, {r}9"));
                add(shifted(op, x, 1, ZR, 9, LSL, 0), &format!("{name} {r}1, {zr}, {r}9"));
                for (kind, shift) in [(LSL, "lsl"), (LSR, "lsr"), (ASR, "asr")] {
                    add(shifted(op, x, 1, 20, 9, kind, 31), &format!("{name} {r}1, {r}20, {r}9, {shift} #31"));
                }
            }
            for (kind, shift) in [(LSL, "lsl"), (LSR, "lsr"), (ASR, "asr")] {
                for by in [1, 7, 31] {
                    add(shift_imm(kind, x, 5, 6, by), &format!("{shift} {r}5, {r}6, #{by}"));
                }
                add(shift_reg(kind, x, 5, 6, 7), &format!("{shift} {r}5, {r}6, {r}7"));
            }
            add(shift_reg(ROR, x, 5, 6, 7), &format!("ror {r}5, {r}6, {r}7"));
            add(ror_imm(x, 5, 6, 7), &format!("ror {r}5, {r}6, #7"));
            add(clz(x, 5, 6), &format!("clz {r}5, {r}6"));
            add(rbit(x, 5, 6), &format!("rbit {r}5, {r}6"));
            add(rev(x, 5, 6), &format!("rev {r}5, {r}6"));
            add(rev16(x, 5, 6), &format!("rev16 {r}5, {r}6"));
            add(madd(x, 1, 2, 3, 4), &format!("madd {r}1, {r}2, {r}3, {r}4"));
            add(msub(x, 1, 2, 3, 4), &format!("msub {r}1, {r}2, {r}3, {r}4"));
            add(sdiv(x, 1, 2, 3), &format!("sdiv {r}1, {r}2, {r}3"));
            add(udiv(x, 1, 2, 3), &format!("udiv {r}1, {r}2, {r}3"));
            add(csel(x, 1, 2, 3, LT), &format!("csel {r}1, {r}2, {r}3, lt"));
            add(csneg(x, 1, 2, 3, MI), &format!("csneg {r}1, {r}2, {r}3, mi"));
            add(adc(x, 1, 2, 3), &format!("adc {r}1, {r}2, {r}3"));
            add(ccmp_imm(x, 4, 1, EQ), &format!("ccmp {r}4, #1, #0, eq"));
            add(cbz(x, 7) | 2 << 5, &format!("cbz {r}7, .+8"));
            add(cbnz(x, 7) | 2 << 5, &format!("cbnz {r}7, .+8"));
            for hw in 0..if x { 4 } else { 2 } {
                let s = hw * 16;
                add(movz(x, 8, 0x1234, hw), &format!("movz {r}8, #0x1234, lsl #{s}"));
                add(movn(x, 8, 0x1234, hw), &format!("movn {r}8, #0x1234, lsl #{s}"));
                add(movk(x, 8, 0x1234, hw), &format!("movk {r}8, #0x1234, lsl #{s}"));
            }
        }
        add(smull(1, 2, 3), "smull x1, w2, w3");
        add(umull(1, 2, 3), "umull x1, w2, w3");
        add(smulh(1, 2, 3), "smulh x1, x2, x3");
        add(umulh(1, 2, 3), "umulh x1, x2, x3");
        add(sxtw(1, 2), "sxtw x1, w2");
        add(cmp_sxtw(1, 2), "cmp x1, w2, sxtw");
        add(mov(1, 2), "mov x1, x2");
        add(mov_w(1, 2), "mov w1, w2");
        add(ldr_x(1, SP, 4095), "ldr x1, [sp, #32760]");
        add(str_x(ZR, SP, 2), "str xzr, [sp, #16]");
        add(ldr_w(1, 2, 3), "ldr w1, [x2, #12]");
        add(ldr_xr(1, SP, 16), "ldr x1, [sp, x16]");
        add(str_xr(1, SP, 16), "str x1, [sp, x16]");
        add(stp(19, 20, SP, 16), "stp x19, x20, [sp, #16]");
        add(ldp(19, 20, SP, 80), "ldp x19, x20, [sp, #80]");
        add(stp_pre(FP, LR, SP, -96), "stp x29, x30, [sp, #-96]!");
        add(ldp_post(FP, LR, SP, 96), "ldp x29, x30, [sp], #96");
        add(add_sp(16), "add sp, sp, x16");
        add(sub_sp(16), "sub sp, sp, x16");

        for (signed, bits, name) in [(false, 8, "uxtb"), (false, 16, "uxth"), (true, 8, "sxtb"), (true, 16, "sxth")] {
            add(ext(signed, bits, 1, 2), &format!("{name} w1, w2"));
            add(cmp_ext(signed, bits, 1, 2), &format!("cmp w1, w2, {name}"));
        }
        add(add_ext(1, SP, 2, 0), "add x1, sp, x2, uxtx");
        add(add_ext(1, SP, 2, 3), "add x1, sp, x2, uxtx #3");
        for (m, op, r) in [
            (Mem::int(0, false, true), "ldrb", "w"), (Mem::int(0, true, true), "ldrsb", "w"), (Mem::int(0, true, false), "strb", "w"),
            (Mem::int(1, false, true), "ldrh", "w"), (Mem::int(1, true, true), "ldrsh", "w"), (Mem::int(1, false, false), "strh", "w"),
            (Mem::int(2, true, true), "ldr", "w"), (Mem::int(2, true, false), "str", "w"),
            (Mem::int(3, true, true), "ldr", "x"), (Mem::int(3, false, false), "str", "x"),
            (Mem::float(0, true), "ldr", "b"), (Mem::float(0, false), "str", "b"),
            (Mem::float(1, true), "ldr", "h"), (Mem::float(2, false), "str", "s"),
            (Mem::float(3, true), "ldr", "d"), (Mem::float(3, false), "str", "d"),
            (Mem::float(4, true), "ldr", "q"), (Mem::float(4, false), "str", "q"),
        ] {
            for off in [0, 1i64 << m.log2, 4095 << m.log2] {
                add(mem_imm(m, 3, SP, off).unwrap(), &format!("{op} {r}3, [sp, #{off}]"));
            }
            for off in [-1i64, -256] {
                add(mem_imm(m, 3, 4, off).unwrap(), &format!("{} {r}3, [x4, #{off}]", op.replace("ldr", "ldur").replace("str", "stur")));
            }
            assert_eq!((mem_imm(m, 0, 0, 4096 << m.log2), mem_imm(m, 0, 0, -257)), (None, None));
            add(mem_post(m, 3, 4, -5), &format!("{op} {r}3, [x4], #-5"));
            add(mem_reg(m, 3, SP, 9, false), &format!("{op} {r}3, [sp, x9]"));
            if m.log2 > 0 {
                add(mem_reg(m, 3, 4, 9, true), &format!("{op} {r}3, [x4, x9, lsl #{}]", m.log2));
            }
        }
        add(stp_d(8, 9, SP, 16), "stp d8, d9, [sp, #16]");
        add(ldp_d(8, 9, SP, 80), "ldp d8, d9, [sp, #80]");
        add(stp_d_pre(8, 9, SP, -96), "stp d8, d9, [sp, #-96]!");
        add(ldp_d_post(8, 9, SP, 96), "ldp d8, d9, [sp], #96");
        add(stp_q(30, 31, SP, 1008), "stp q30, q31, [sp, #1008]");
        add(ldp_q(30, 31, 5, 32), "ldp q30, q31, [x5, #32]");
        for (op, name) in [(FADD, "fadd"), (FSUB, "fsub"), (FMUL, "fmul"), (FDIV, "fdiv")] {
            add(fp3(op, 1, 20, 31), &format!("{name} d1, d20, d31"));
        }
        for (op, name) in [
            (FMOV, "fmov"), (FABS, "fabs"), (FNEG, "fneg"), (FSQRT, "fsqrt"),
            (FRINTP, "frintp"), (FRINTM, "frintm"), (FRINTZ, "frintz"), (FRINTA, "frinta"),
        ] {
            add(fp2(op, 1, 20), &format!("{name} d1, d20"));
        }
        add(fcmp(1, 20), "fcmp d1, d20");
        add(fcmp_zero(9), "fcmp d9, #0.0");
        add(fmov_dx(1, 20), "fmov d1, x20");
        add(fmov_xd(1, 20), "fmov x1, d20");
        add(fmov_sw(1, 20), "fmov s1, w20");
        add(fmov_ws(1, 20), "fmov w1, s20");
        add(cnt_8b(1, 20), "cnt v1.8b, v20.8b");
        add(addv_8b(1, 20), "addv b1, v20.8b");
        add(fcvt_d_s(1, 20), "fcvt d1, s20");
        add(fcvt_s_d(1, 20), "fcvt s1, d20");
        add(fp_s(fp3(FADD, 1, 2, 3), true), "fadd s1, s2, s3");
        add(fp_s(fp3(FSUB, 1, 2, 3), true), "fsub s1, s2, s3");
        add(fp_s(fp3(FMUL, 1, 2, 3), true), "fmul s1, s2, s3");
        add(fp_s(fp3(FDIV, 1, 2, 3), true), "fdiv s1, s2, s3");
        add(fp_s(fp2(FABS, 1, 2), true), "fabs s1, s2");
        add(fp_s(fp2(FNEG, 1, 2), true), "fneg s1, s2");
        add(fp_s(fp2(FSQRT, 1, 2), true), "fsqrt s1, s2");
        add(fp_s(fp2(FRINTM, 1, 2), true), "frintm s1, s2");
        add(fp_s(fp2(FRINTP, 1, 2), true), "frintp s1, s2");
        add(fp_s(fp2(FRINTZ, 1, 2), true), "frintz s1, s2");
        add(fp_s(fp2(FRINTA, 1, 2), true), "frinta s1, s2");
        add(fp_s(fcmp(2, 3), true), "fcmp s2, s3");
        add(fp_s(fcmp_zero(2), true), "fcmp s2, #0.0");
        for x in [false, true] {
            let r = if x { "x" } else { "w" };
            for (signed, s) in [(true, "s"), (false, "u")] {
                add(cvt_to_f(signed, x, 1, 20), &format!("{s}cvtf d1, {r}20"));
                add(fp_s(cvt_to_f(signed, x, 1, 20), true), &format!("{s}cvtf s1, {r}20"));
                add(cvt_from_f(signed, x, 1, 20, 0), &format!("fcvtz{s} {r}1, d20"));
                add(fp_s(cvt_from_f(signed, x, 1, 20, 0), true), &format!("fcvtz{s} {r}1, s20"));
                add(cvt_from_f(signed, x, 1, 20, 24), &format!("fcvtz{s} {r}1, d20, #24"));
                add(fp_s(cvt_from_f(signed, x, 1, 20, 24), true), &format!("fcvtz{s} {r}1, s20, #24"));
            }
        }
        // Every floating-point immediate there is.
        for sign in ["", "-"] {
            for n in 16..32 {
                for r in -3..5 {
                    let v = n as f64 / 16.0 * 2f64.powi(r);
                    let mut code = vec![];
                    fmov_imm(&mut code, 7, if sign == "" { v } else { -v }.to_bits(), 17);
                    assert_eq!(code.len(), 1);
                    add(code[0], &format!("fmov d7, #{sign}{v:?}"));
                }
            }
        }

        // Every logical immediate there is.
        for x in [false, true] {
            let r = if x { "x" } else { "w" };
            let width = if x { 64u32 } else { 32 };
            let mut size = 2;
            while size <= width {
                for ones in 1..size {
                    for rotate in 0..size {
                        let mask = !0u64 >> (64 - size);
                        let e = (1u64 << ones) - 1;
                        let e = if rotate == 0 { e } else { (e >> rotate | e << (size - rotate)) & mask };
                        let mut v = 0u64;
                        for k in 0..width / size {
                            v |= e << (k * size);
                        }
                        let field = bitmask(v, x).unwrap_or_else(|| panic!("{v:#x}"));
                        add(logic_imm(AND, x, 1, 2, field), &format!("and {r}1, {r}2, #{v:#x}"));
                    }
                }
                size *= 2;
            }
            let field = bitmask(0xFF, x).unwrap();
            add(logic_imm(ORR, x, 1, 2, field), &format!("orr {r}1, {r}2, #0xff"));
            add(logic_imm(EOR, x, 1, 2, field), &format!("eor {r}1, {r}2, #0xff"));
        }

        let text: String = cases.iter().map(|(_, t)| format!("{t}\n")).collect();
        let words = assemble(&text);
        assert_eq!(words.len(), cases.len());
        for ((ours, text), theirs) in cases.iter().zip(words) {
            assert_eq!(*ours, theirs, "{text}: ours {ours:#010x}, assembler {theirs:#010x}");
        }
    }

    #[test]
    fn bitmask_rejects_what_cannot_be_encoded() {
        for v in [0, !0, 5, 0x1234_5678, 0xFFFF_0000_0000_0001 ^ 0x10] {
            assert_eq!(bitmask(v, true), None, "{v:#x}");
        }
        assert_eq!(bitmask(0xFFFF_FFFF, false), None);
        assert_eq!(arith_imm(4097), None);
        assert_eq!(arith_imm(1 << 24), None);
        for (v, len) in [(0.0, 1), (-0.0, 2), (0.1, 5), (33.0, 3), (0.0625, 2), (f64::INFINITY, 2), (f64::NAN, 2)] {
            let mut code = vec![];
            fmov_imm(&mut code, 0, f64::to_bits(v), 17);
            assert_eq!(code.len(), len, "{v}");
        }
    }

    /// Executes mov/orr sequences in a tiny model.
    #[test]
    fn constants_load_correctly() {
        let mut values = vec![0u64, 1, 0xFFFF, 0x1_0000, 0xFFFF_FFFF, 0xFFFF_0000, 0x8000_0000, !0, 1 << 63, !(1 << 63), 0xFF];
        let mut s = 1u64;
        for k in 0..4000 {
            s = s.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            let keep = [0xFFFF, 0xFFFF_0000, 0xFFFF_0000_FFFF, !0, 0xFFFF_FFFF][k % 5];
            values.extend([s & keep, s | !keep, s & 0xFFFF_FFFF & keep, (s & 0xFF) * 0x0101_0101_0101_0101]);
        }
        for v in values {
            let mut code = vec![];
            mov_imm(&mut code, 0, v);
            assert!(code.len() <= 4);
            let mut r = 0u64;
            for w in code {
                let x = w >> 31 != 0;
                let (hw, imm) = (w >> 21 & 3, (w >> 5 & 0xFFFF) as u64);
                let width = if x { !0 } else { 0xFFFF_FFFF };
                r = match w & 0x7F80_0000 {
                    0x5280_0000 => imm << (16 * hw),
                    0x1280_0000 => !(imm << (16 * hw)) & width,
                    0x7280_0000 => r & !(0xFFFF << (16 * hw)) | imm << (16 * hw),
                    0x3200_0000 | 0x3280_0000 => {
                        assert_eq!(logic_imm(ORR, x, 0, ZR, bitmask(v, x).unwrap()), w);
                        v
                    }
                    _ => panic!("unexpected {w:#x}"),
                };
            }
            assert_eq!(r, v);
        }
    }
}
