//! ARM64 encodings that the first tier does not need. The rest come from
//! `pon_codegen::enc`. Register fields that the allocator fills in are zero.
pub use pon_codegen::enc::*;

/// NEON lane arithmetic. log is the log2 of the element size in bytes.
pub fn lane_op(op: pon_ssa::Lane, log: u32, float: bool, d: u32, n: u32, m: u32) -> u32 {
    use pon_ssa::Lane::*;
    let bits = match op {
        Add if float => 0x4e20d400 | (log - 2) << 22, Sub if float => 0x4ea0d400 | (log - 2) << 22,
        Mul if float => 0x6e20dc00 | (log - 2) << 22, Div if float => 0x6e20fc00 | (log - 2) << 22,
        Add => 0x4e208400 | log << 22, Sub => 0x6e208400 | log << 22,
        Mul => 0x4e209c00 | log << 22,
        And => 0x4e201c00, Or => 0x4ea01c00, Xor => 0x6e201c00,
        _ => unreachable!(),
    };
    bits | m << 16 | n << 5 | d
}
/// Shift each lane by a constant.
pub fn shift_lane(left: bool, signed: bool, log: u32, by: u32, d: u32, n: u32) -> u32 {
    let bits = 8 << log;
    (if left { 0x4f00_5400 | (bits + by) << 16 } else { 0x4f00_0400 | (!signed as u32) << 29 | (2 * bits - by) << 16 }) | n << 5 | d
}
pub fn dup_lane(log: u32, float: bool, d: u32, n: u32) -> u32 {
    (if float { 0x4e000400 } else { 0x4e000c00 }) | 1 << (16 + log) | n << 5 | d
}
pub fn insert_high_d(d: u32, n: u32) -> u32 { 0x4e181c00 | n << 5 | d }
pub fn sum_lanes(log: u32, half: bool, d: u32, n: u32) -> u32 {
    let bits = if log == 3 { 0x5ef1b800 } else { 0x0e31b800 | (!half as u32) << 30 | log << 22 };
    bits | n << 5 | d
}

pub const ORN_: u32 = 0x2A20_0000;
pub const ANDS: u32 = 0x6A00_0000;

pub const fn sf(x: bool) -> u32 { (x as u32) << 31 }
/// Three-register form of one of the shifted-register opcodes.
pub const fn sh(op: u32, x: bool, kind: u32, amount: u32) -> u32 { op | sf(x) | kind << 22 | amount << 10 }
/// ADD/ADDS/SUB/SUBS xd, xn, wm, sxtw #amount
pub const fn ext_sxtw(op: u32, amount: u32) -> u32 { op | 1 << 31 | 0x0020_0000 | 6 << 13 | amount << 10 }
/// Immediate form of ADD/ADDS/SUB/SUBS; `imm` from `arith_imm`.
pub const fn arith_i(op: u32, x: bool, imm: u32) -> u32 { op ^ 0x1A00_0000 | sf(x) | imm << 10 }
pub const fn ands_i(x: bool, field: u32) -> u32 { 0x7200_0000 | sf(x) | field << 10 }
/// Unsigned (or signed) bitfield move.
pub const fn bfm(signed: bool, x: bool, immr: u32, imms: u32) -> u32 {
    (if signed { 0x1300_0000 } else { 0x5300_0000 }) | sf(x) | (x as u32) << 22 | immr << 16 | imms << 10
}
/// Bits lsb.. of the source, `width` of them, moved to bit 0.
pub const fn bfx(signed: bool, x: bool, lsb: u32, width: u32) -> u32 { bfm(signed, x, lsb, lsb + width - 1) }
/// The low `width` bits of the source moved up to bit `lsb`, zeros below.
pub const fn bfiz(signed: bool, x: bool, lsb: u32, width: u32) -> u32 {
    let bits = if x { 64 } else { 32 };
    bfm(signed, x, (bits - lsb) % bits, width - 1)
}
pub const fn extr(x: bool, lsb: u32) -> u32 { 0x1380_0000 | sf(x) | (x as u32) << 22 | lsb << 10 }
/// d = cond ? n : m, m + 1, ~m or -m.
pub const CSEL: u32 = 0x1A80_0000;
pub const CSINC: u32 = 0x1A80_0400;
pub const CSINV: u32 = 0x5A80_0000;
pub const CSNEG: u32 = 0x5A80_0400;
pub const fn cs(op: u32, x: bool, cond: u32) -> u32 { op | sf(x) | cond << 12 }
/// If `cond`, compare n with m; otherwise set the flags to `nzcv`.
pub const fn ccmp_r(x: bool, nzcv: u32, cond: u32) -> u32 { 0x7A40_0000 | sf(x) | cond << 12 | nzcv }
/// The same with a 5-bit immediate, compared (or, for `neg`, its negation).
pub const fn ccmp_i(neg: bool, x: bool, imm5: u32, nzcv: u32, cond: u32) -> u32 {
    (if neg { 0x3A40_0800 } else { 0x7A40_0800 }) | sf(x) | imm5 << 16 | cond << 12 | nzcv
}
/// The register is in bits 0-4, as for cbz.
pub const fn tbz(nz: bool, bit: u32) -> u32 { 0x3600_0000 | (nz as u32) << 24 | (bit >> 5) << 31 | (bit & 31) << 19 }
pub const MADD: u32 = 0x1B00_0000;
pub const MSUB: u32 = 0x1B00_8000;
pub const SMADDL: u32 = 0x9B20_0000;
pub const SMSUBL: u32 = 0x9B20_8000;
pub const UMADDL: u32 = 0x9BA0_0000;
pub const SMULH: u32 = 0x9B40_7C00;
pub const UMULH: u32 = 0x9BC0_7C00;
pub const ADC_X: u32 = 0x9A00_0000;
pub const SBC_X: u32 = 0xDA00_0000;
pub const SDIV: u32 = 0x1AC0_0C00;
pub const UDIV: u32 = 0x1AC0_0800;
pub const SXTW: u32 = 0x9340_7C00;

// ---------------------------------------------------------------- F64

pub const FADD: u32 = 0x1E60_2800;
pub const FSUB: u32 = 0x1E60_3800;
pub const FMUL: u32 = 0x1E60_0800;
pub const FDIV: u32 = 0x1E60_1800;
/// d = -(n * m), rounded once
pub const FNMUL: u32 = 0x1E60_8800;
/// d = n * m + a, rounded once
pub const FMADD: u32 = 0x1F40_0000;
/// d = |n - m|, rounded once
pub const FABD: u32 = 0x7EE0_D400;
pub const FCMP: u32 = 0x1E60_2000;
/// fcmp dn, #0.0
pub const FCMP_ZERO: u32 = 0x1E60_2008;
pub const FMOV: u32 = 0x1E60_4000;
pub const FABS: u32 = 0x1E60_C000;
pub const FNEG: u32 = 0x1E61_4000;
pub const FSQRT: u32 = 0x1E61_C000;
pub const FRINTP: u32 = 0x1E64_C000;
pub const FRINTM: u32 = 0x1E65_4000;
pub const FRINTZ: u32 = 0x1E65_C000;
pub const FRINTA: u32 = 0x1E66_4000;
/// The same for two f64 side by side. `vector` makes the forms for f32 of them.
pub const FADD_2D: u32 = 0x4E60_D400;
pub const FSUB_2D: u32 = 0x4EE0_D400;
pub const FMUL_2D: u32 = 0x6E60_DC00;
pub const FDIV_2D: u32 = 0x6E60_FC00;
pub const FNEG_2D: u32 = 0x6EE0_F800;
pub const FSQRT_2D: u32 = 0x6EE1_F800;
/// The lower halves of n and m side by side
pub const ZIP1_2D: u32 = 0x4EC0_3800;
pub const ZIP1_2S: u32 = 0x0E80_3800;
/// All numbers of n times the first one of m. The other sizes come from `vector` as well.
pub const FMUL_BY_2D: u32 = 0x4FC0_9000;
/// d = the first number in n + the second one
pub const FADDP_2D: u32 = 0x7E70_D800;
/// d = the second number in n
pub const DUP_D1: u32 = 0x5E18_0400;
pub const DUP_S1: u32 = 0x5E0C_0400;
/// All 16 bytes of n; the register number is wanted twice.
pub const fn mov_q(d: u32, n: u32) -> u32 { 0x4EA0_1C00 | n << 16 | n << 5 | d }
pub fn vector(op: u32, ty: pon_ir::Ty) -> u32 {
    match ty { pon_ir::Ty::F64x2 => op, pon_ir::Ty::F32x4 => op & !(1 << 22), _ => op & !(1 << 22 | 1 << 30) }
}
/// Clears bit 22 to turn a double-precision scalar float opcode into single-precision (`s`).
pub const fn fp_s(op: u32, single: bool) -> u32 { if single { op & !(1 << 22) } else { op } }
/// Float width conversion: `fcvt dd, sn` and `fcvt sd, dn`.
pub const FCVT_DS: u32 = 0x1E22_C000;
pub const FCVT_SD: u32 = 0x1E62_4000;
/// fmov xd, dn and fmov dd, xn
pub const FMOV_XD: u32 = 0x9E66_0000;
pub const FMOV_DX: u32 = 0x9E67_0000;
pub const FMOV_WS: u32 = 0x1E26_0000;
pub const FMOV_SW: u32 = 0x1E27_0000;
pub const CNT_8B: u32 = 0x0E20_5800;
pub const ADDV_8B: u32 = 0x0E31_B800;
/// movi dd, #0
pub const FZERO: u32 = 0x2F00_E400;
/// Integer to F64.
pub const fn icvtf(signed: bool, x: bool) -> u32 { sf(x) | if signed { 0x1E62_0000 } else { 0x1E63_0000 } }
// Rounding of `fcvt`: up, down, toward zero, to nearest with halves away from zero.
pub const TO_P: u32 = 0x0008_0000;
pub const TO_M: u32 = 0x0010_0000;
pub const TO_Z: u32 = 0x0018_0000;
pub const TO_A: u32 = 0x0004_0000;
/// F64 to integer. Saturates, and turns NaN into 0.
pub const fn fcvt(mode: u32, signed: bool, x: bool) -> u32 { 0x1E60_0000 | mode | (!signed as u32) << 16 | sf(x) }
pub const fn fcsel(cond: u32) -> u32 { 0x1E60_0C00 | cond << 12 }
pub const fn fccmp(nzcv: u32, cond: u32) -> u32 { 0x1E60_0400 | cond << 12 | nzcv }
/// fmov dd, #v, if there is such an immediate: +-(16..32)/16 * 2^(-3..=4).
pub fn fmov_imm(bits: u64) -> Option<u32> {
    let exp = bits >> 54 & 0x1FF;
    if bits & 0xFFFF_FFFF_FFFF != 0 || exp != 0x100 && exp != 0x0FF { return None; }
    let imm = bits >> 56 & 0x80 | (exp & 1) << 6 | bits >> 48 & 0x3F;
    Some(0x1E60_1000 | (imm as u32) << 13)
}

/// xd = the address so many bytes from here, and a jump to xn.
pub const ADR: u32 = 0x1000_0000;
pub const BR: u32 = 0xD61F_0000;

// ---------------------------------------------------------------- Memory

/// What a load or store does, apart from how it forms its address.
pub const fn mem_op(log: u32, float: bool, opc: u32) -> u32 { (log & 3) << 30 | (float as u32) << 26 | opc << 22 }
pub const LDR_Q: u32 = mem_op(0, true, 3);
pub const STR_Q: u32 = mem_op(0, true, 2);
/// log2 of the size in memory.
pub const fn mem_log(op: u32) -> u32 { if op & 0x0480_0000 == 0x0480_0000 { 4 } else { op >> 30 } }
/// [xn, #off], if there is a form for it.
pub fn mem_at(op: u32, off: i64) -> Option<u32> {
    let log = mem_log(op);
    if off >= 0 && off & ((1 << log) - 1) == 0 && off >> log < 4096 { return Some(op | 0x3900_0000 | ((off >> log) as u32) << 10); }
    (-256..256).contains(&off).then(|| op | 0x3800_0000 | (off as u32 & 0x1FF) << 12)
}
// How the index of `mem_index` is extended to 64 bits.
pub const UXTW: u32 = 2;
pub const UXTX: u32 = 3;
pub const SXTW_INDEX: u32 = 6;
/// [xn, xm], where the index is first extended, then multiplied by the size if `scaled`.
pub const fn mem_index(op: u32, extend: u32, scaled: bool) -> u32 { op | 0x3820_0800 | extend << 13 | (scaled as u32) << 12 }
/// The stp or ldp that does the work of two instructions from `mem_at`, the
/// first of which comes first in the code.
pub fn pair_up(first: u32, second: u32) -> Option<u32> {
    const FIELDS: u32 = 0xFFC0_0000;
    let op = first & FIELDS;
    if op != second & FIELDS || first >> 5 & 31 != second >> 5 & 31 { return None; }
    let two = match op {
        0xB900_0000 => 0x2900_0000, 0xB940_0000 => 0x2940_0000, 0xF900_0000 => 0xA900_0000, 0xF940_0000 => 0xA940_0000,
        0xFD00_0000 => 0x6D00_0000, 0xFD40_0000 => 0x6D40_0000, 0x3D80_0000 => 0xAD00_0000, 0x3DC0_0000 => 0xAD40_0000,
        _ => return None,
    };
    let (i, j) = (first >> 10 & 0xFFF, second >> 10 & 0xFFF);
    let (base, r, s) = (first >> 5 & 31, first & 31, second & 31);
    let load = two & 0x0040_0000 != 0;
    // The second load must not depend on the first.
    if load && (r == s || r == base && two >> 26 & 1 == 0) { return None; }
    let (at, a, b) = if j == i + 1 { (i, r, s) } else if i == j + 1 { (j, s, r) } else { return None };
    (at < 64).then_some(two | at << 15 | b << 10 | base << 5 | a)
}
/// Like `stp` and `ldp`, for d registers.
pub const fn stp_d(a: u32, b: u32, n: u32, bytes: i32) -> u32 { stp(a, b, n, bytes) & 0x3FFF_FFFF | 0x4400_0000 }
pub const fn ldp_d(a: u32, b: u32, n: u32, bytes: i32) -> u32 { ldp(a, b, n, bytes) & 0x3FFF_FFFF | 0x4400_0000 }
pub const fn stp_d_pre(a: u32, b: u32, n: u32, bytes: i32) -> u32 { stp_pre(a, b, n, bytes) & 0x3FFF_FFFF | 0x4400_0000 }
pub const fn ldp_d_post(a: u32, b: u32, n: u32, bytes: i32) -> u32 { ldp_post(a, b, n, bytes) & 0x3FFF_FFFF | 0x4400_0000 }
/// str da, [xn, #-bytes]! and ldr da, [xn], #bytes
pub const fn str_d_pre(a: u32, n: u32, bytes: i32) -> u32 { 0xFC00_0C00 | (bytes as u32 & 0x1FF) << 12 | n << 5 | a }
pub const fn ldr_d_post(a: u32, n: u32, bytes: i32) -> u32 { 0xFC40_0400 | (bytes as u32 & 0x1FF) << 12 | n << 5 | a }
/// xd = xn + xm, where register 31 as `d` or `n` is sp. `extend` and `by` as for an index.
pub const fn add_ext(d: u32, n: u32, m: u32, extend: u32, by: u32) -> u32 { 0x8B20_0000 | m << 16 | extend << 13 | by << 10 | n << 5 | d }

/// Number of instructions `mov_imm` uses.
pub fn mov_len(v: u64) -> u32 {
    if v < 0x1_0000 { return 1; }
    let halves = if v >> 32 != 0 { 4 } else { 2 };
    let half = |i: u32| (v >> (16 * i)) as u32 & 0xFFFF;
    let zeros = (0..halves).filter(|&i| half(i) == 0).count() as u32;
    let ones = (0..halves).filter(|&i| half(i) == 0xFFFF).count() as u32;
    let n = halves - zeros.max(ones);
    if n > 1 && bitmask(v, halves == 4).is_some() { 1 } else { n.max(1) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[cfg(target_arch = "aarch64")]
    fn assemble(text: &str) -> Vec<u32> {
        let dir = std::env::temp_dir().join(format!("pon-emit-enc-{}", std::process::id()));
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
        let mut add = |word: u32, text: String| cases.push((word, text));
        {
            use pon_ssa::Lane::*;
            for (log, shape) in ["16b", "8h", "4s", "2d"].into_iter().enumerate() {
                let log = log as u32;
                let reg = if log == 3 { "x" } else { "w" };
                add(dup_lane(log, false, 1, 2), format!("dup v1.{shape}, {reg}2"));
                for (token, name) in [(Add, "add"), (Sub, "sub"), (Mul, "mul")] {
                    if token == Mul && log == 3 { continue }
                    add(lane_op(token, log, false, 1, 2, 3), format!("{name} v1.{shape}, v2.{shape}, v3.{shape}"));
                }
                if log < 3 {
                    let lane = shape.chars().last().unwrap();
                    add(sum_lanes(log, false, 1, 2), format!("addv {lane}1, v2.{shape}"));
                }
            }
            for (log, shape) in [(1, "8h"), (2, "4s"), (3, "2d")] {
                for by in [1, 7, (8 << log) - 1] {
                    add(shift_lane(true, false, log, by, 1, 2), format!("shl v1.{shape}, v2.{shape}, #{by}"));
                    add(shift_lane(false, false, log, by, 1, 2), format!("ushr v1.{shape}, v2.{shape}, #{by}"));
                    add(shift_lane(false, true, log, by, 1, 2), format!("sshr v1.{shape}, v2.{shape}, #{by}"));
                }
            }
            for (log, shape) in [(2, "4s"), (3, "2d")] {
                for (token, name) in [(Add, "fadd"), (Sub, "fsub"), (Mul, "fmul"), (Div, "fdiv")] {
                    add(lane_op(token, log, true, 1, 2, 3), format!("{name} v1.{shape}, v2.{shape}, v3.{shape}"));
                }
            }
            for (token, name) in [(And, "and"), (Or, "orr"), (Xor, "eor")] {
                add(lane_op(token, 0, false, 1, 2, 3), format!("{name} v1.16b, v2.16b, v3.16b"));
            }
            add(dup_lane(2, true, 1, 2), "dup v1.4s, v2.s[0]".into());
            add(dup_lane(3, true, 1, 2), "dup v1.2d, v2.d[0]".into());
            add(insert_high_d(1, 2), "ins v1.d[1], x2".into());
            add(sum_lanes(3, false, 1, 2), "addp d1, v2.2d".into());
            add(sum_lanes(0, true, 1, 2), "addv b1, v2.8b".into());
        }
        let (d, n, m, a) = (1, 2 << 5, 3 << 16, 4 << 10);
        for x in [false, true] {
            let r = if x { "x" } else { "w" };
            let bits = if x { 64 } else { 32 };
            for (op, name) in [(ADD, "add"), (ADDS, "adds"), (SUB, "sub"), (SUBS, "subs")] {
                for v in [0u64, 1, 4095, 4096, 0xFFF000] {
                    add(arith_i(op, x, arith_imm(v).unwrap()) | n | d, format!("{name} {r}1, {r}2, #{v}"));
                }
            }
            for (op, name) in [(ORN_, "orn"), (ANDS, "ands"), (ORR, "orr")] {
                for (kind, s) in [(LSL, "lsl"), (LSR, "lsr"), (ASR, "asr"), (ROR, "ror")] {
                    add(sh(op, x, kind, 5) | n | m | d, format!("{name} {r}1, {r}2, {r}3, {s} #5"));
                }
            }
            add(ands_i(x, bitmask(0xFF0, x).unwrap()) | n | d, format!("ands {r}1, {r}2, #0xff0"));
            for (signed, s) in [(false, "u"), (true, "s")] {
                for lsb in [0, 1, 7, bits - 1] {
                    for width in [1, 5, bits - lsb] {
                        if lsb + width <= bits {
                            add(bfx(signed, x, lsb, width) | n | d, format!("{s}bfx {r}1, {r}2, #{lsb}, #{width}"));
                            add(bfiz(signed, x, lsb, width) | n | d, format!("{s}bfiz {r}1, {r}2, #{lsb}, #{width}"));
                        }
                    }
                }
            }
            add(extr(x, 7) | n | m | d, format!("extr {r}1, {r}2, {r}3, #7"));
            for (op, name) in [(CSEL, "csel"), (CSINC, "csinc"), (CSINV, "csinv"), (CSNEG, "csneg")] {
                add(cs(op, x, LT) | n | m | d, format!("{name} {r}1, {r}2, {r}3, lt"));
            }
            add(ccmp_r(x, 8, GE) | n | m, format!("ccmp {r}2, {r}3, #8, ge"));
            add(ccmp_i(false, x, 31, 4, NE) | n, format!("ccmp {r}2, #31, #4, ne"));
            add(ccmp_i(true, x, 7, 1, EQ) | n, format!("ccmn {r}2, #7, #1, eq"));
            for bit in [0, 5, bits - 1] {
                add(tbz(false, bit) | 1 | 2 << 5, format!("tbz {r}1, #{bit}, .+8"));
                add(tbz(true, bit) | 1 | 2 << 5, format!("tbnz {r}1, #{bit}, .+8"));
            }
            add(MADD | sf(x) | d | n | m | a, format!("madd {r}1, {r}2, {r}3, {r}4"));
            add(MSUB | sf(x) | d | n | m | a, format!("msub {r}1, {r}2, {r}3, {r}4"));
            add(SDIV | sf(x) | d | n | m, format!("sdiv {r}1, {r}2, {r}3"));
            add(UDIV | sf(x) | d | n | m, format!("udiv {r}1, {r}2, {r}3"));
        }
        for (op, name) in [(ADD, "add"), (ADDS, "adds"), (SUB, "sub"), (SUBS, "subs")] {
            add(ext_sxtw(op, 0) | n | m | d, format!("{name} x1, x2, w3, sxtw"));
            add(ext_sxtw(op, 4) | n | m | d, format!("{name} x1, x2, w3, sxtw #4"));
        }
        add(SMADDL | d | n | m | a, "smaddl x1, w2, w3, x4".into());
        add(SMSUBL | d | n | m | a, "smsubl x1, w2, w3, x4".into());
        add(UMADDL | d | n | m | a, "umaddl x1, w2, w3, x4".into());
        add(SMULH | d | n | m, "smulh x1, x2, x3".into());
        add(UMULH | d | n | m, "umulh x1, x2, x3".into());
        add(ADC_X | d | n | m, "adc x1, x2, x3".into());
        add(SBC_X | d | n | m, "sbc x1, x2, x3".into());
        add(SXTW | d | n, "sxtw x1, w2".into());
        for (op, name) in [(FADD, "fadd"), (FSUB, "fsub"), (FMUL, "fmul"), (FDIV, "fdiv"), (FNMUL, "fnmul"), (FABD, "fabd")] {
            add(op | d | n | m, format!("{name} d1, d2, d3"));
            add(fp_s(op, true) | d | n | m, format!("{name} s1, s2, s3"));
        }
        for (op, name) in [(FADD_2D, "fadd"), (FSUB_2D, "fsub"), (FMUL_2D, "fmul"), (FDIV_2D, "fdiv")] {
            for (ty, l) in [(pon_ir::Ty::F64x2, "2d"), (pon_ir::Ty::F32x4, "4s"), (pon_ir::Ty::F32x2, "2s")] { add(vector(op, ty) | d | n | m, format!("{name} v1.{l}, v2.{l}, v3.{l}")); }
        }
        for (op, name) in [(FNEG_2D, "fneg"), (FSQRT_2D, "fsqrt")] {
            for (ty, l) in [(pon_ir::Ty::F64x2, "2d"), (pon_ir::Ty::F32x4, "4s"), (pon_ir::Ty::F32x2, "2s")] { add(vector(op, ty) | d | n, format!("{name} v1.{l}, v2.{l}")); }
        }
        for (ty, l, e) in [(pon_ir::Ty::F64x2, "2d", "d"), (pon_ir::Ty::F32x4, "4s", "s"), (pon_ir::Ty::F32x2, "2s", "s")] {
            for r in [3, 19] { add(vector(FMUL_BY_2D, ty) | d | n | r << 16, format!("fmul v1.{l}, v2.{l}, v{r}.{e}[0]")); }
        }
        add(FADDP_2D | d | n, "faddp d1, v2.2d".into());
        add(fp_s(FADDP_2D, true) | d | n, "faddp s1, v2.2s".into());
        add(ZIP1_2D | d | n | m, "zip1 v1.2d, v2.2d, v3.2d".into());
        add(ZIP1_2S | d | n | m, "zip1 v1.2s, v2.2s, v3.2s".into());
        add(DUP_D1 | d | n, "mov d1, v2.d[1]".into());
        add(DUP_S1 | d | n, "mov s1, v2.s[1]".into());
        add(mov_q(1, 2), "mov v1.16b, v2.16b".into());
        add(FMADD | d | n | m | a, "fmadd d1, d2, d3, d4".into());
        add(fp_s(FMADD, true) | d | n | m | a, "fmadd s1, s2, s3, s4".into());
        for (op, name) in [
            (FMOV, "fmov"), (FABS, "fabs"), (FNEG, "fneg"), (FSQRT, "fsqrt"),
            (FRINTP, "frintp"), (FRINTM, "frintm"), (FRINTZ, "frintz"), (FRINTA, "frinta"),
        ] {
            add(op | d | n, format!("{name} d1, d2"));
            add(fp_s(op, true) | d | n, format!("{name} s1, s2"));
        }
        add(FCVT_DS | d | n, "fcvt d1, s2".into());
        add(FCVT_SD | d | n, "fcvt s1, d2".into());
        add(FCMP | n | m, "fcmp d2, d3".into());
        add(fp_s(FCMP, true) | n | m, "fcmp s2, s3".into());
        add(FCMP_ZERO | n, "fcmp d2, #0.0".into());
        add(fp_s(FCMP_ZERO, true) | n, "fcmp s2, #0.0".into());
        add(FMOV_XD | d | n, "fmov x1, d2".into());
        add(FMOV_DX | d | n, "fmov d1, x2".into());
        add(FZERO | d, "movi d1, #0".into());
        add(fcsel(MI) | d | n | m, "fcsel d1, d2, d3, mi".into());
        add(fp_s(fcsel(MI), true) | d | n | m, "fcsel s1, s2, s3, mi".into());
        add(fccmp(1, LS) | n | m, "fccmp d2, d3, #1, ls".into());
        add(fp_s(fccmp(1, LS), true) | n | m, "fccmp s2, s3, #1, ls".into());
        for x in [false, true] {
            let r = if x { "x" } else { "w" };
            for (signed, s) in [(true, "s"), (false, "u")] {
                add(icvtf(signed, x) | d | n, format!("{s}cvtf d1, {r}2"));
                add(fp_s(icvtf(signed, x), true) | d | n, format!("{s}cvtf s1, {r}2"));
                for (mode, c) in [(TO_P, "p"), (TO_M, "m"), (TO_Z, "z"), (TO_A, "a")] {
                    add(fcvt(mode, signed, x) | d | n, format!("fcvt{c}{s} {r}1, d2"));
                    add(fp_s(fcvt(mode, signed, x), true) | d | n, format!("fcvt{c}{s} {r}1, s2"));
                }
            }
        }
        for sign in [1.0, -1.0] {
            for (e, k) in (-3..=4).flat_map(|e| (16..32).map(move |k| (e, k))) {
                let v = sign * k as f64 / 16.0 * f64::powi(2.0, e);
                add(fmov_imm(v.to_bits()).unwrap() | d, format!("fmov d1, #{v:?}"));
            }
        }
        for v in [0.0, 0.1, 33.0, 0.0625, 1.03125, f64::INFINITY, f64::NAN, 1e300, -0.0] { assert_eq!(fmov_imm(f64::to_bits(v)), None, "{v}"); }
        let ops = [
            (0, false, 0, "strb", "w"), (0, false, 1, "ldrb", "w"), (0, false, 2, "ldrsb", "x"), (0, false, 3, "ldrsb", "w"),
            (1, false, 0, "strh", "w"), (1, false, 1, "ldrh", "w"), (1, false, 2, "ldrsh", "x"), (1, false, 3, "ldrsh", "w"),
            (2, false, 0, "str", "w"), (2, false, 1, "ldr", "w"), (2, false, 2, "ldrsw", "x"),
            (3, false, 0, "str", "x"), (3, false, 1, "ldr", "x"),
            (0, true, 0, "str", "b"), (1, true, 1, "ldr", "h"), (2, true, 0, "str", "s"), (3, true, 0, "str", "d"), (3, true, 1, "ldr", "d"),
            (4, true, 2, "str", "q"), (4, true, 3, "ldr", "q"),
        ];
        for (log, float, opc, name, r) in ops {
            let op = mem_op(log, float, opc);
            assert_eq!(mem_log(op), log);
            for k in [0, 1, 63, 4095] { add(mem_at(op, k << log).unwrap() | d | n, format!("{name} {r}1, [x2, #{}]", k << log)); }
            let u = name.replacen("r", "ur", 1);
            for off in [-1, -256, if log == 0 { -3 } else { 255 }] { add(mem_at(op, off).unwrap() | d | n, format!("{u} {r}1, [x2, #{off}]")); }
            assert_eq!(mem_at(op, 4096 << log), None);
            assert_eq!(mem_at(op, -257), None);
            add(mem_index(op, UXTX, false) | d | n | m, format!("{name} {r}1, [x2, x3]"));
            if log > 0 { add(mem_index(op, UXTX, true) | d | n | m, format!("{name} {r}1, [x2, x3, lsl #{log}]")); }
            if log > 0 { add(mem_index(op, SXTW_INDEX, true) | d | n | m, format!("{name} {r}1, [x2, w3, sxtw #{log}]")); }
            add(mem_index(op, UXTW, false) | d | n | m, format!("{name} {r}1, [x2, w3, uxtw]"));
        }
        for (log, float, r) in [(2, false, "w"), (3, false, "x"), (3, true, "d"), (4, true, "q")] {
            for load in [false, true] {
                let op = mem_op(log, float, load as u32 | if log == 4 { 2 } else { 0 });
                let word = |t: u32, k: i64| mem_at(op, k << log).unwrap() | n | t;
                let name = if load { "ldp" } else { "stp" };
                add(pair_up(word(4, 5), word(1, 6)).unwrap(), format!("{name} {r}4, {r}1, [x2, #{}]", 5 << log));
                add(pair_up(word(4, 63), word(1, 62)).unwrap(), format!("{name} {r}1, {r}4, [x2, #{}]", 62 << log));
                for (a, b) in [(word(4, 5), word(1, 7)), (word(4, 5), word(1, 5)), (word(4, 64), word(1, 65)), (word(4, 5), word(1, 6) | 1 << 5)] { assert_eq!(pair_up(a, b), None); }
                assert_eq!(pair_up(word(1, 5), word(1, 6)).is_none(), load);
                assert_eq!(pair_up(word(2, 5), word(1, 6)).is_none(), load && !float);
                assert!(pair_up(word(1, 5), word(2, 6)).is_some());
            }
        }
        add(stp_d(8, 9, SP, 16), "stp d8, d9, [sp, #16]".into());
        add(ldp_d(8, 9, SP, 16), "ldp d8, d9, [sp, #16]".into());
        add(stp_d_pre(8, 9, SP, -32), "stp d8, d9, [sp, #-32]!".into());
        add(ldp_d_post(8, 9, SP, 32), "ldp d8, d9, [sp], #32".into());
        add(str_d_pre(8, SP, -64), "str d8, [sp, #-64]!".into());
        add(ldr_d_post(8, SP, 64), "ldr d8, [sp], #64".into());
        add(add_ext(1, SP, 3, UXTX, 0), "add x1, sp, x3".into());
        add(add_ext(1, 2, 3, SXTW_INDEX, 2), "add x1, x2, w3, sxtw #2".into());
        add(add_ext(1, 2, 3, UXTX, 3), "add x1, x2, x3, uxtx #3".into());
        let words = assemble(&cases.iter().map(|(_, t)| format!("{t}\n")).collect::<String>());
        assert_eq!(words.len(), cases.len());
        for ((ours, text), theirs) in cases.iter().zip(words) {
            assert_eq!(*ours, theirs, "{text}: ours {ours:#010x}, assembler {theirs:#010x}");
        }
    }

    #[test]
    fn constant_lengths_agree() {
        let mut s = 1u64;
        for k in 0..20000 {
            s = s.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            let keep = [0xFFFF, 0xFFFF_0000, 0xFFFF_0000_FFFF, !0, 0xFFFF_FFFF, 0xFFFF_0000_0000_0000][k % 6];
            for v in [s & keep, s | !keep, s & 0xFFFF_FFFF & keep, (s & 0xFF) * 0x0101_0101_0101_0101, 1 << (k % 64), !0 << (k % 64)] {
                let mut code = vec![];
                mov_imm(&mut code, 0, v);
                assert_eq!(code.len() as u32, mov_len(v), "{v:#x}");
            }
        }
    }
}
