//! x86-64 instruction encoder (x86-64 v1 / SSE2 baseline, plus optional SSE4.1 / POPCNT).
//!
//! `x` selects the 64-bit operand form where 32-bit and 64-bit forms exist.
//! Checked against the system assembler across register pairs, operand sizes,
//! REX/SIB/disp8/RIP-relative addressing, and immediate boundaries by the tests below.

// General-purpose registers (hardware encoding 0..15).
pub const RAX: u8 = 0;
pub const RCX: u8 = 1;
pub const RDX: u8 = 2;
pub const RBX: u8 = 3;
pub const RSP: u8 = 4;
pub const RBP: u8 = 5;
pub const RSI: u8 = 6;
pub const RDI: u8 = 7;
pub const R8: u8 = 8;
pub const R9: u8 = 9;
pub const R10: u8 = 10;
pub const R11: u8 = 11;
pub const R12: u8 = 12;
pub const R13: u8 = 13;
pub const R14: u8 = 14;
pub const R15: u8 = 15;

// SSE2 XMM registers (hardware encoding 0..15).
pub const XMM0: u8 = 0;
pub const XMM1: u8 = 1;
pub const XMM2: u8 = 2;
pub const XMM3: u8 = 3;
pub const XMM4: u8 = 4;
pub const XMM5: u8 = 5;
pub const XMM6: u8 = 6;
pub const XMM7: u8 = 7;
pub const XMM8: u8 = 8;
pub const XMM9: u8 = 9;
pub const XMM10: u8 = 10;
pub const XMM11: u8 = 11;
pub const XMM12: u8 = 12;
pub const XMM13: u8 = 13;
pub const XMM14: u8 = 14;
pub const XMM15: u8 = 15;

/// Condition codes (hardware encoding 0..15). Flipping bit 0 inverts a condition.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Cc {
    O = 0x0,
    NO = 0x1,
    B = 0x2,
    AE = 0x3,
    E = 0x4,
    NE = 0x5,
    BE = 0x6,
    A = 0x7,
    S = 0x8,
    NS = 0x9,
    P = 0xA,
    NP = 0xB,
    L = 0xC,
    GE = 0xD,
    LE = 0xE,
    G = 0xF,
}

impl Cc {
    #[inline]
    pub const fn invert(self) -> Cc {
        match self as u8 ^ 1 {
            0x0 => Cc::O,
            0x1 => Cc::NO,
            0x2 => Cc::B,
            0x3 => Cc::AE,
            0x4 => Cc::E,
            0x5 => Cc::NE,
            0x6 => Cc::BE,
            0x7 => Cc::A,
            0x8 => Cc::S,
            0x9 => Cc::NS,
            0xA => Cc::P,
            0xB => Cc::NP,
            0xC => Cc::L,
            0xD => Cc::GE,
            0xE => Cc::LE,
            _ => Cc::G,
        }
    }
}

/// Operand width for instructions that support all four integer sizes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Width {
    B8 = 0,
    B16 = 1,
    B32 = 2,
    B64 = 3,
}

/// ALU operations (hardware ModRM `/digit` and primary opcode `op << 3`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Alu {
    Add = 0,
    Or = 1,
    Adc = 2,
    Sbb = 3,
    And = 4,
    Sub = 5,
    Xor = 6,
    Cmp = 7,
}

/// Shift and rotate operations (hardware ModRM `/digit` for group 2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Shift {
    Rol = 0,
    Ror = 1,
    Shl = 4,
    Shr = 5,
    Sar = 7,
}

/// Memory operand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mem {
    /// `[base + disp]`
    Base { base: u8, disp: i32 },
    /// `[base + index * (1 << scale) + disp]` (`scale` in 0..=3, `index != RSP`)
    Index { base: u8, index: u8, scale: u8, disp: i32 },
    /// `[rip + disp32]`
    RipRel(i32),
}

impl Mem {
    #[inline]
    pub const fn base(base: u8, disp: i32) -> Mem { Mem::Base { base, disp } }
    #[inline]
    pub const fn index(base: u8, index: u8, scale: u8, disp: i32) -> Mem {
        Mem::Index { base, index, scale, disp }
    }
    #[inline]
    pub const fn rip(disp: i32) -> Mem { Mem::RipRel(disp) }
}

// ---------------------------------------------------------------- Internal prefix & ModRM helpers

#[inline]
fn emit_rex(out: &mut Vec<u8>, w: bool, r: u8, x: u8, b: u8, force: bool) {
    let bits = (w as u8) << 3 | ((r >> 3) & 1) << 2 | ((x >> 3) & 1) << 1 | ((b >> 3) & 1);
    if bits != 0 || force {
        out.push(0x40 | bits);
    }
}

#[inline]
fn emit_rex_rr(out: &mut Vec<u8>, w: bool, reg: u8, rm: u8, force: bool) {
    debug_assert!(reg < 16 && rm < 16);
    emit_rex(out, w, reg, 0, rm, force);
}

#[inline]
fn emit_rex_mem(out: &mut Vec<u8>, w: bool, reg: u8, mem: Mem, force: bool) {
    debug_assert!(reg < 16);
    match mem {
        Mem::Base { base, .. } => {
            debug_assert!(base < 16);
            emit_rex(out, w, reg, 0, base, force);
        }
        Mem::Index { base, index, scale, .. } => {
            debug_assert!(base < 16 && index < 16 && index != RSP && scale <= 3);
            emit_rex(out, w, reg, index, base, force);
        }
        Mem::RipRel(_) => emit_rex(out, w, reg, 0, 0, force),
    }
}

#[inline]
fn emit_modrm_rr(out: &mut Vec<u8>, reg: u8, rm: u8) {
    debug_assert!(reg < 16 && rm < 16);
    out.push(0xC0 | ((reg & 7) << 3) | (rm & 7));
}

#[inline]
const fn mod_for_disp(base_lo: u8, disp: i32) -> u8 {
    if disp == 0 && base_lo != 5 {
        0x00
    } else if disp >= -128 && disp <= 127 {
        0x40
    } else {
        0x80
    }
}

#[inline]
fn emit_modrm_mem(out: &mut Vec<u8>, reg: u8, mem: Mem) {
    debug_assert!(reg < 16);
    let r = (reg & 7) << 3;
    match mem {
        Mem::RipRel(disp) => {
            out.push(r | 5);
            out.extend_from_slice(&disp.to_le_bytes());
        }
        Mem::Base { base, disp } => {
            debug_assert!(base < 16);
            let b = base & 7;
            let m = mod_for_disp(b, disp);
            out.push(m | r | b);
            if b == 4 {
                // RSP / R12 require a SIB byte with index=4 (none), base=4.
                out.push(0x24);
            }
            match m {
                0x40 => out.push(disp as i8 as u8),
                0x80 => out.extend_from_slice(&disp.to_le_bytes()),
                _ => {}
            }
        }
        Mem::Index { base, index, scale, disp } => {
            debug_assert!(base < 16 && index < 16 && index != RSP && scale <= 3);
            let b = base & 7;
            let idx = index & 7;
            let m = mod_for_disp(b, disp);
            out.push(m | r | 4);
            out.push((scale << 6) | (idx << 3) | b);
            match m {
                0x40 => out.push(disp as i8 as u8),
                0x80 => out.extend_from_slice(&disp.to_le_bytes()),
                _ => {}
            }
        }
    }
}

/// True if an 8-bit register needs a REX prefix to select the uniform low byte
/// (`spl`, `bpl`, `sil`, `dil`, or `r8b..r15b`) instead of `ah..bh`.
#[inline]
const fn need_rex8(r: u8) -> bool { r >= 4 }

// ---------------------------------------------------------------- Control flow & misc

#[inline]
pub fn ret(out: &mut Vec<u8>) { out.push(0xC3); }
#[inline]
pub fn nop(out: &mut Vec<u8>) { out.push(0x90); }
/// Fills up to a multiple of `to` with instructions that do nothing, as few as possible.
pub fn align(out: &mut Vec<u8>, to: usize) {
    const NOPS: [&[u8]; 10] = [
        &[],
        &[0x90],
        &[0x66, 0x90],
        &[0x0F, 0x1F, 0x00],
        &[0x0F, 0x1F, 0x40, 0x00],
        &[0x0F, 0x1F, 0x44, 0x00, 0x00],
        &[0x66, 0x0F, 0x1F, 0x44, 0x00, 0x00],
        &[0x0F, 0x1F, 0x80, 0x00, 0x00, 0x00, 0x00],
        &[0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00],
        &[0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00],
    ];
    let mut left = out.len().next_multiple_of(to) - out.len();
    while left > 0 {
        let n = left.min(9);
        out.extend_from_slice(NOPS[n]);
        left -= n;
    }
}
#[inline]
pub fn ud2(out: &mut Vec<u8>) { out.extend_from_slice(&[0x0F, 0x0B]); }
#[inline]
pub fn int3(out: &mut Vec<u8>) { out.push(0xCC); }
#[inline]
pub fn mfence(out: &mut Vec<u8>) { out.extend_from_slice(&[0x0F, 0xAE, 0xF0]); }
#[inline]
pub fn pause(out: &mut Vec<u8>) { out.extend_from_slice(&[0xF3, 0x90]); }
#[inline]
pub fn cwd(out: &mut Vec<u8>) { out.extend_from_slice(&[0x66, 0x99]); }
#[inline]
pub fn cdq(out: &mut Vec<u8>) { out.push(0x99); }
#[inline]
pub fn cqo(out: &mut Vec<u8>) { out.extend_from_slice(&[0x48, 0x99]); }
#[inline]
pub fn rep_movsb(out: &mut Vec<u8>) { out.extend_from_slice(&[0xF3, 0xA4]); }
#[inline]
pub fn rep_stosb(out: &mut Vec<u8>) { out.extend_from_slice(&[0xF3, 0xAA]); }

/// `jmp rel32`. Returns the byte offset of the 4-byte displacement for patching.
#[inline]
pub fn jmp_rel32(out: &mut Vec<u8>, disp: i32) -> usize {
    out.push(0xE9);
    let at = out.len();
    out.extend_from_slice(&disp.to_le_bytes());
    at
}

/// `jmp rel8`. Returns the byte offset of the 1-byte displacement for patching.
#[inline]
pub fn jmp_rel8(out: &mut Vec<u8>, disp: i8) -> usize {
    out.push(0xEB);
    let at = out.len();
    out.push(disp as u8);
    at
}

#[inline]
pub fn jmp_reg(out: &mut Vec<u8>, r: u8) {
    emit_rex_rr(out, false, 0, r, false);
    out.push(0xFF);
    emit_modrm_rr(out, 4, r);
}

#[inline]
pub fn jmp_mem(out: &mut Vec<u8>, mem: Mem) {
    emit_rex_mem(out, false, 0, mem, false);
    out.push(0xFF);
    emit_modrm_mem(out, 4, mem);
}

/// `jcc rel32`. Returns the byte offset of the 4-byte displacement for patching.
#[inline]
pub fn jcc_rel32(out: &mut Vec<u8>, cc: Cc, disp: i32) -> usize {
    out.push(0x0F);
    out.push(0x80 | cc as u8);
    let at = out.len();
    out.extend_from_slice(&disp.to_le_bytes());
    at
}

/// `jcc rel8`. Returns the byte offset of the 1-byte displacement for patching.
#[inline]
pub fn jcc_rel8(out: &mut Vec<u8>, cc: Cc, disp: i8) -> usize {
    out.push(0x70 | cc as u8);
    let at = out.len();
    out.push(disp as u8);
    at
}

/// `call rel32`. Returns the byte offset of the 4-byte displacement for patching.
#[inline]
pub fn call_rel32(out: &mut Vec<u8>, disp: i32) -> usize {
    out.push(0xE8);
    let at = out.len();
    out.extend_from_slice(&disp.to_le_bytes());
    at
}

#[inline]
pub fn call_reg(out: &mut Vec<u8>, r: u8) {
    emit_rex_rr(out, false, 0, r, false);
    out.push(0xFF);
    emit_modrm_rr(out, 2, r);
}

#[inline]
pub fn call_mem(out: &mut Vec<u8>, mem: Mem) {
    emit_rex_mem(out, false, 0, mem, false);
    out.push(0xFF);
    emit_modrm_mem(out, 2, mem);
}

/// Patches a 4-byte PC-relative displacement at `disp_at` to jump/call `target`.
#[inline]
pub fn patch_rel32(buf: &mut [u8], disp_at: usize, target: usize) {
    let diff = (target as isize) - (disp_at as isize + 4);
    let disp = i32::try_from(diff).expect("x86-64 rel32 branch out of range");
    buf[disp_at..disp_at + 4].copy_from_slice(&disp.to_le_bytes());
}

/// Go to where a table leads `v - from` to, of which only the lowest `bits` count. Returns the places of the jump
/// for more than `last` and of the address of the table, which `table_words` writes. `index` and `base` are overwritten.
pub fn table_jump(out: &mut Vec<u8>, bits: u32, v: u8, from: u64, last: i32, index: u8, base: u8) -> (usize, usize) {
    let x = bits == 64;
    let less = if x { from.wrapping_neg() as i64 } else { (from as u32).wrapping_neg() as i32 as i64 };
    let mut r = index;
    if from == 0 {
        match bits { 8 => movzx_rr8(out, index, v), 16 => movzx_rr16(out, index, v), 32 => mov_rr(out, false, index, v), _ => r = v }
    } else {
        if let Ok(less) = i32::try_from(less) { lea(out, x, index, Mem::base(v, less)) } else {
            mov_imm64(out, base, from);
            mov_rr(out, true, index, v);
            alu_rr(out, Alu::Sub, true, index, base);
        }
        match bits { 8 => movzx_rr8(out, index, index), 16 => movzx_rr16(out, index, index), _ => {} }
    }
    alu_ri(out, Alu::Cmp, x, r, last);
    let other = jcc_rel32(out, Cc::A, 0);
    lea(out, true, base, Mem::rip(0));
    let table = out.len() - 4;
    movsxd_rm(out, index, Mem::index(base, r, 2, 0));
    alu_rr(out, Alu::Add, true, index, base);
    jmp_reg(out, index);
    (other, table)
}
/// A table behind the code: how far it is from there to each target.
pub fn table_words(out: &mut Vec<u8>, table: usize, to: impl Iterator<Item = usize>) {
    align(out, 4);
    let here = out.len();
    patch_rel32(out, table, here);
    for t in to { out.extend_from_slice(&((t as i64 - here as i64) as i32).to_le_bytes()) }
}

/// Patches a 1-byte PC-relative displacement at `disp_at` to jump to `target`.
#[inline]
pub fn patch_rel8(buf: &mut [u8], disp_at: usize, target: usize) {
    let diff = (target as isize) - (disp_at as isize + 1);
    let disp = i8::try_from(diff).expect("x86-64 rel8 branch out of range");
    buf[disp_at] = disp as u8;
}

#[inline]
pub fn push(out: &mut Vec<u8>, r: u8) {
    debug_assert!(r < 16);
    if r >= 8 { out.push(0x41); }
    out.push(0x50 | (r & 7));
}

#[inline]
pub fn pop(out: &mut Vec<u8>, r: u8) {
    debug_assert!(r < 16);
    if r >= 8 { out.push(0x41); }
    out.push(0x58 | (r & 7));
}

// ---------------------------------------------------------------- Moves, constants, LEA, extensions

#[inline]
pub fn mov_rr(out: &mut Vec<u8>, x: bool, dst: u8, src: u8) {
    emit_rex_rr(out, x, src, dst, false);
    out.push(0x89);
    emit_modrm_rr(out, src, dst);
}

/// `mov dst32, imm32` (zero-extends to 64 bits) when `!x`, or `mov dst64, sign_ext(imm32)` when `x`.
#[inline]
pub fn mov_imm32(out: &mut Vec<u8>, x: bool, dst: u8, imm: i32) {
    debug_assert!(dst < 16);
    if x {
        emit_rex_rr(out, true, 0, dst, false);
        out.push(0xC7);
        emit_modrm_rr(out, 0, dst);
        out.extend_from_slice(&imm.to_le_bytes());
    } else {
        if dst >= 8 { out.push(0x41); }
        out.push(0xB8 | (dst & 7));
        out.extend_from_slice(&imm.to_le_bytes());
    }
}

/// `movabs dst64, imm64`.
#[inline]
pub fn mov_imm64(out: &mut Vec<u8>, dst: u8, imm: u64) {
    debug_assert!(dst < 16);
    emit_rex_rr(out, true, 0, dst, false);
    out.push(0xB8 | (dst & 7));
    out.extend_from_slice(&imm.to_le_bytes());
}

/// Shortest sequence to load 64-bit constant `v` into `dst`.
/// Uses `xor e, e` (clobbers flags) only when `clobber_flags` is true.
#[inline]
pub fn mov_imm(out: &mut Vec<u8>, dst: u8, v: u64, clobber_flags: bool) {
    if v == 0 && clobber_flags {
        alu_rr(out, Alu::Xor, false, dst, dst);
    } else if v <= u32::MAX as u64 {
        mov_imm32(out, false, dst, v as u32 as i32);
    } else if (v as i64) >= i32::MIN as i64 && (v as i64) <= i32::MAX as i64 {
        mov_imm32(out, true, dst, v as i32);
    } else {
        mov_imm64(out, dst, v);
    }
}

/// Byte length of `mov_imm(out, dst, v, clobber_flags)` for register-allocator remat cost.
#[inline]
pub const fn mov_imm_len(dst: u8, v: u64, clobber_flags: bool) -> usize {
    let hi = (dst >= 8) as usize;
    if v == 0 && clobber_flags {
        2 + hi
    } else if v <= u32::MAX as u64 {
        5 + hi
    } else if (v as i64) >= i32::MIN as i64 && (v as i64) <= i32::MAX as i64 {
        7
    } else {
        10
    }
}

#[inline]
pub fn lea(out: &mut Vec<u8>, x: bool, dst: u8, mem: Mem) {
    emit_rex_mem(out, x, dst, mem, false);
    out.push(0x8D);
    emit_modrm_mem(out, dst, mem);
}

// Loads
#[inline]
pub fn mov_rm(out: &mut Vec<u8>, x: bool, dst: u8, mem: Mem) {
    emit_rex_mem(out, x, dst, mem, false);
    out.push(0x8B);
    emit_modrm_mem(out, dst, mem);
}

/// `movzx dst32, byte ptr [mem]` (zero-extends to all 64 bits).
#[inline]
pub fn movzx_rm8(out: &mut Vec<u8>, dst: u8, mem: Mem) {
    emit_rex_mem(out, false, dst, mem, false);
    out.extend_from_slice(&[0x0F, 0xB6]);
    emit_modrm_mem(out, dst, mem);
}

/// `movzx dst32, word ptr [mem]` (zero-extends to all 64 bits).
#[inline]
pub fn movzx_rm16(out: &mut Vec<u8>, dst: u8, mem: Mem) {
    emit_rex_mem(out, false, dst, mem, false);
    out.extend_from_slice(&[0x0F, 0xB7]);
    emit_modrm_mem(out, dst, mem);
}

#[inline]
pub fn movsx_rm8(out: &mut Vec<u8>, x: bool, dst: u8, mem: Mem) {
    emit_rex_mem(out, x, dst, mem, false);
    out.extend_from_slice(&[0x0F, 0xBE]);
    emit_modrm_mem(out, dst, mem);
}

#[inline]
pub fn movsx_rm16(out: &mut Vec<u8>, x: bool, dst: u8, mem: Mem) {
    emit_rex_mem(out, x, dst, mem, false);
    out.extend_from_slice(&[0x0F, 0xBF]);
    emit_modrm_mem(out, dst, mem);
}

#[inline]
pub fn movsxd_rm(out: &mut Vec<u8>, dst: u8, mem: Mem) {
    emit_rex_mem(out, true, dst, mem, false);
    out.push(0x63);
    emit_modrm_mem(out, dst, mem);
}

// Register-to-register extensions
#[inline]
pub fn movzx_rr8(out: &mut Vec<u8>, dst: u8, src: u8) {
    emit_rex_rr(out, false, dst, src, need_rex8(src));
    out.extend_from_slice(&[0x0F, 0xB6]);
    emit_modrm_rr(out, dst, src);
}

#[inline]
pub fn movzx_rr16(out: &mut Vec<u8>, dst: u8, src: u8) {
    emit_rex_rr(out, false, dst, src, false);
    out.extend_from_slice(&[0x0F, 0xB7]);
    emit_modrm_rr(out, dst, src);
}

#[inline]
pub fn movsx_rr8(out: &mut Vec<u8>, x: bool, dst: u8, src: u8) {
    emit_rex_rr(out, x, dst, src, need_rex8(src));
    out.extend_from_slice(&[0x0F, 0xBE]);
    emit_modrm_rr(out, dst, src);
}

#[inline]
pub fn movsx_rr16(out: &mut Vec<u8>, x: bool, dst: u8, src: u8) {
    emit_rex_rr(out, x, dst, src, false);
    out.extend_from_slice(&[0x0F, 0xBF]);
    emit_modrm_rr(out, dst, src);
}

#[inline]
pub fn movsxd_rr(out: &mut Vec<u8>, dst: u8, src: u8) {
    emit_rex_rr(out, true, dst, src, false);
    out.push(0x63);
    emit_modrm_rr(out, dst, src);
}

// Stores
#[inline]
pub fn mov_mr(out: &mut Vec<u8>, x: bool, mem: Mem, src: u8) {
    emit_rex_mem(out, x, src, mem, false);
    out.push(0x89);
    emit_modrm_mem(out, src, mem);
}

#[inline]
pub fn mov_mr16(out: &mut Vec<u8>, mem: Mem, src: u8) {
    out.push(0x66);
    emit_rex_mem(out, false, src, mem, false);
    out.push(0x89);
    emit_modrm_mem(out, src, mem);
}

#[inline]
pub fn mov_mr8(out: &mut Vec<u8>, mem: Mem, src: u8) {
    emit_rex_mem(out, false, src, mem, need_rex8(src));
    out.push(0x88);
    emit_modrm_mem(out, src, mem);
}

#[inline]
pub fn mov_mi(out: &mut Vec<u8>, x: bool, mem: Mem, imm: i32) {
    emit_rex_mem(out, x, 0, mem, false);
    out.push(0xC7);
    emit_modrm_mem(out, 0, mem);
    out.extend_from_slice(&imm.to_le_bytes());
}

#[inline]
pub fn mov_mi16(out: &mut Vec<u8>, mem: Mem, imm: i16) {
    out.push(0x66);
    emit_rex_mem(out, false, 0, mem, false);
    out.push(0xC7);
    emit_modrm_mem(out, 0, mem);
    out.extend_from_slice(&imm.to_le_bytes());
}

#[inline]
pub fn mov_mi8(out: &mut Vec<u8>, mem: Mem, imm: i8) {
    emit_rex_mem(out, false, 0, mem, false);
    out.push(0xC6);
    emit_modrm_mem(out, 0, mem);
    out.push(imm as u8);
}

// ---------------------------------------------------------------- ALU

#[inline]
pub fn alu_rr(out: &mut Vec<u8>, op: Alu, x: bool, dst: u8, src: u8) {
    emit_rex_rr(out, x, src, dst, false);
    out.push((op as u8) << 3 | 0x01);
    emit_modrm_rr(out, src, dst);
}

#[inline]
pub fn alu_rm(out: &mut Vec<u8>, op: Alu, x: bool, dst: u8, mem: Mem) {
    emit_rex_mem(out, x, dst, mem, false);
    out.push((op as u8) << 3 | 0x03);
    emit_modrm_mem(out, dst, mem);
}

#[inline]
pub fn alu_mr(out: &mut Vec<u8>, op: Alu, x: bool, mem: Mem, src: u8) {
    emit_rex_mem(out, x, src, mem, false);
    out.push((op as u8) << 3 | 0x01);
    emit_modrm_mem(out, src, mem);
}

#[inline]
pub fn alu_ri(out: &mut Vec<u8>, op: Alu, x: bool, dst: u8, imm: i32) {
    emit_rex_rr(out, x, 0, dst, false);
    if let Ok(imm8) = i8::try_from(imm) {
        out.push(0x83);
        emit_modrm_rr(out, op as u8, dst);
        out.push(imm8 as u8);
    } else if dst == RAX {
        out.push((op as u8) << 3 | 0x05);
        out.extend_from_slice(&imm.to_le_bytes());
    } else {
        out.push(0x81);
        emit_modrm_rr(out, op as u8, dst);
        out.extend_from_slice(&imm.to_le_bytes());
    }
}

#[inline]
pub fn alu_mi(out: &mut Vec<u8>, op: Alu, x: bool, mem: Mem, imm: i32) {
    emit_rex_mem(out, x, 0, mem, false);
    if let Ok(imm8) = i8::try_from(imm) {
        out.push(0x83);
        emit_modrm_mem(out, op as u8, mem);
        out.push(imm8 as u8);
    } else {
        out.push(0x81);
        emit_modrm_mem(out, op as u8, mem);
        out.extend_from_slice(&imm.to_le_bytes());
    }
}

/// 8-bit ALU with a byte in memory.
#[inline]
pub fn alu8_rm(out: &mut Vec<u8>, op: Alu, dst: u8, mem: Mem) {
    emit_rex_mem(out, false, dst, mem, need_rex8(dst));
    out.push((op as u8) << 3 | 0x02);
    emit_modrm_mem(out, dst, mem);
}

#[inline]
pub fn alu8_mi(out: &mut Vec<u8>, op: Alu, mem: Mem, imm: i8) {
    emit_rex_mem(out, false, 0, mem, false);
    out.push(0x80);
    emit_modrm_mem(out, op as u8, mem);
    out.push(imm as u8);
}

#[inline]
pub fn alu16_rm(out: &mut Vec<u8>, op: Alu, dst: u8, mem: Mem) {
    out.push(0x66);
    alu_rm(out, op, false, dst, mem);
}

/// 16 bits in memory and a sign-extended byte. (An immediate of 16 bits would be slow to decode.)
#[inline]
pub fn alu16_mi8(out: &mut Vec<u8>, op: Alu, mem: Mem, imm: i8) {
    out.push(0x66);
    alu_mi(out, op, false, mem, imm as i32);
}

/// 8-bit ALU (for checked `i8`/`u8` add/sub overflow flags and byte comparisons).
#[inline]
pub fn alu8_rr(out: &mut Vec<u8>, op: Alu, dst: u8, src: u8) {
    emit_rex_rr(out, false, src, dst, need_rex8(dst) || need_rex8(src));
    out.push((op as u8) << 3);
    emit_modrm_rr(out, src, dst);
}

#[inline]
pub fn alu8_ri(out: &mut Vec<u8>, op: Alu, dst: u8, imm: i8) {
    if dst == RAX {
        out.push((op as u8) << 3 | 0x04);
        out.push(imm as u8);
    } else {
        emit_rex_rr(out, false, 0, dst, need_rex8(dst));
        out.push(0x80);
        emit_modrm_rr(out, op as u8, dst);
        out.push(imm as u8);
    }
}

/// 16-bit ALU (for checked `i16`/`u16` add/sub overflow flags).
#[inline]
pub fn alu16_rr(out: &mut Vec<u8>, op: Alu, dst: u8, src: u8) {
    out.push(0x66);
    emit_rex_rr(out, false, src, dst, false);
    out.push((op as u8) << 3 | 0x01);
    emit_modrm_rr(out, src, dst);
}

#[inline]
pub fn alu16_ri(out: &mut Vec<u8>, op: Alu, dst: u8, imm: i16) {
    out.push(0x66);
    emit_rex_rr(out, false, 0, dst, false);
    if let Ok(imm8) = i8::try_from(imm) {
        out.push(0x83);
        emit_modrm_rr(out, op as u8, dst);
        out.push(imm8 as u8);
    } else if dst == RAX {
        out.push((op as u8) << 3 | 0x05);
        out.extend_from_slice(&imm.to_le_bytes());
    } else {
        out.push(0x81);
        emit_modrm_rr(out, op as u8, dst);
        out.extend_from_slice(&imm.to_le_bytes());
    }
}

#[inline]
pub fn test_rr(out: &mut Vec<u8>, x: bool, a: u8, b: u8) {
    emit_rex_rr(out, x, b, a, false);
    out.push(0x85);
    emit_modrm_rr(out, b, a);
}

#[inline]
pub fn test_ri(out: &mut Vec<u8>, x: bool, a: u8, imm: i32) {
    emit_rex_rr(out, x, 0, a, false);
    if a == RAX {
        out.push(0xA9);
    } else {
        out.push(0xF7);
        emit_modrm_rr(out, 0, a);
    }
    out.extend_from_slice(&imm.to_le_bytes());
}

#[inline]
pub fn test8_rr(out: &mut Vec<u8>, a: u8, b: u8) {
    emit_rex_rr(out, false, b, a, need_rex8(a) || need_rex8(b));
    out.push(0x84);
    emit_modrm_rr(out, b, a);
}

#[inline]
pub fn test8_ri(out: &mut Vec<u8>, a: u8, imm: u8) {
    if a == RAX {
        out.push(0xA8);
    } else {
        emit_rex_rr(out, false, 0, a, need_rex8(a));
        out.push(0xF6);
        emit_modrm_rr(out, 0, a);
    }
    out.push(imm);
}

#[inline]
pub fn neg(out: &mut Vec<u8>, x: bool, dst: u8) {
    emit_rex_rr(out, x, 0, dst, false);
    out.push(0xF7);
    emit_modrm_rr(out, 3, dst);
}

#[inline]
pub fn neg8(out: &mut Vec<u8>, dst: u8) {
    emit_rex_rr(out, false, 0, dst, need_rex8(dst));
    out.push(0xF6);
    emit_modrm_rr(out, 3, dst);
}

#[inline]
pub fn neg16(out: &mut Vec<u8>, dst: u8) {
    out.push(0x66);
    emit_rex_rr(out, false, 0, dst, false);
    out.push(0xF7);
    emit_modrm_rr(out, 3, dst);
}

#[inline]
pub fn not(out: &mut Vec<u8>, x: bool, dst: u8) {
    emit_rex_rr(out, x, 0, dst, false);
    out.push(0xF7);
    emit_modrm_rr(out, 2, dst);
}

// ---------------------------------------------------------------- Multiply, divide, shifts, bits, cmov/setcc

#[inline]
pub fn imul_rr(out: &mut Vec<u8>, x: bool, dst: u8, src: u8) {
    emit_rex_rr(out, x, dst, src, false);
    out.extend_from_slice(&[0x0F, 0xAF]);
    emit_modrm_rr(out, dst, src);
}

#[inline]
pub fn imul_rm(out: &mut Vec<u8>, x: bool, dst: u8, mem: Mem) {
    emit_rex_mem(out, x, dst, mem, false);
    out.extend_from_slice(&[0x0F, 0xAF]);
    emit_modrm_mem(out, dst, mem);
}

#[inline]
pub fn imul_rri(out: &mut Vec<u8>, x: bool, dst: u8, src: u8, imm: i32) {
    emit_rex_rr(out, x, dst, src, false);
    if let Ok(imm8) = i8::try_from(imm) {
        out.push(0x6B);
        emit_modrm_rr(out, dst, src);
        out.push(imm8 as u8);
    } else {
        out.push(0x69);
        emit_modrm_rr(out, dst, src);
        out.extend_from_slice(&imm.to_le_bytes());
    }
}

/// 1-operand unsigned multiply: `rdx:rax = rax * src` (or `edx:eax = eax * src`).
#[inline]
pub fn mul1(out: &mut Vec<u8>, x: bool, src: u8) {
    emit_rex_rr(out, x, 0, src, false);
    out.push(0xF7);
    emit_modrm_rr(out, 4, src);
}

/// 1-operand signed multiply: `rdx:rax = rax * src` (or `edx:eax = eax * src`).
#[inline]
pub fn imul1(out: &mut Vec<u8>, x: bool, src: u8) {
    emit_rex_rr(out, x, 0, src, false);
    out.push(0xF7);
    emit_modrm_rr(out, 5, src);
}

/// `ax = al * src8` (unsigned; OF/CF set on 8-bit overflow).
#[inline]
pub fn mul8(out: &mut Vec<u8>, src: u8) {
    emit_rex_rr(out, false, 0, src, need_rex8(src));
    out.push(0xF6);
    emit_modrm_rr(out, 4, src);
}

/// `ax = al * src8` (signed; OF/CF set on 8-bit overflow).
#[inline]
pub fn imul8(out: &mut Vec<u8>, src: u8) {
    emit_rex_rr(out, false, 0, src, need_rex8(src));
    out.push(0xF6);
    emit_modrm_rr(out, 5, src);
}

/// `dx:ax = ax * src16` (unsigned; OF/CF set on 16-bit overflow).
#[inline]
pub fn mul16(out: &mut Vec<u8>, src: u8) {
    out.push(0x66);
    emit_rex_rr(out, false, 0, src, false);
    out.push(0xF7);
    emit_modrm_rr(out, 4, src);
}

/// `dx:ax = ax * src16` (signed; OF/CF set on 16-bit overflow).
#[inline]
pub fn imul16(out: &mut Vec<u8>, src: u8) {
    out.push(0x66);
    emit_rex_rr(out, false, 0, src, false);
    out.push(0xF7);
    emit_modrm_rr(out, 5, src);
}

/// Unsigned divide `rdx:rax / src` -> quotient `rax`, remainder `rdx`.
#[inline]
pub fn div(out: &mut Vec<u8>, x: bool, src: u8) {
    emit_rex_rr(out, x, 0, src, false);
    out.push(0xF7);
    emit_modrm_rr(out, 6, src);
}

/// Signed divide `rdx:rax / src` -> quotient `rax`, remainder `rdx`.
#[inline]
pub fn idiv(out: &mut Vec<u8>, x: bool, src: u8) {
    emit_rex_rr(out, x, 0, src, false);
    out.push(0xF7);
    emit_modrm_rr(out, 7, src);
}

#[inline]
pub fn shift_cl(out: &mut Vec<u8>, op: Shift, x: bool, dst: u8) {
    emit_rex_rr(out, x, 0, dst, false);
    out.push(0xD3);
    emit_modrm_rr(out, op as u8, dst);
}

#[inline]
pub fn shift_imm(out: &mut Vec<u8>, op: Shift, x: bool, dst: u8, count: u8) {
    emit_rex_rr(out, x, 0, dst, false);
    if count == 1 {
        out.push(0xD1);
        emit_modrm_rr(out, op as u8, dst);
    } else {
        out.push(0xC1);
        emit_modrm_rr(out, op as u8, dst);
        out.push(count);
    }
}

#[inline]
pub fn shift8_cl(out: &mut Vec<u8>, op: Shift, dst: u8) {
    emit_rex_rr(out, false, 0, dst, need_rex8(dst));
    out.push(0xD2);
    emit_modrm_rr(out, op as u8, dst);
}

#[inline]
pub fn shift8_imm(out: &mut Vec<u8>, op: Shift, dst: u8, count: u8) {
    emit_rex_rr(out, false, 0, dst, need_rex8(dst));
    if count == 1 {
        out.push(0xD0);
        emit_modrm_rr(out, op as u8, dst);
    } else {
        out.push(0xC0);
        emit_modrm_rr(out, op as u8, dst);
        out.push(count);
    }
}

#[inline]
pub fn shift16_cl(out: &mut Vec<u8>, op: Shift, dst: u8) {
    out.push(0x66);
    emit_rex_rr(out, false, 0, dst, false);
    out.push(0xD3);
    emit_modrm_rr(out, op as u8, dst);
}

#[inline]
pub fn shift16_imm(out: &mut Vec<u8>, op: Shift, dst: u8, count: u8) {
    out.push(0x66);
    emit_rex_rr(out, false, 0, dst, false);
    if count == 1 {
        out.push(0xD1);
        emit_modrm_rr(out, op as u8, dst);
    } else {
        out.push(0xC1);
        emit_modrm_rr(out, op as u8, dst);
        out.push(count);
    }
}

/// Double-precision shift left/right (`shld`/`shrd`), useful for 128-bit shifts.
#[inline]
pub fn shld_imm(out: &mut Vec<u8>, x: bool, dst: u8, src: u8, count: u8) {
    emit_rex_rr(out, x, src, dst, false);
    out.extend_from_slice(&[0x0F, 0xA4]);
    emit_modrm_rr(out, src, dst);
    out.push(count);
}

#[inline]
pub fn shld_cl(out: &mut Vec<u8>, x: bool, dst: u8, src: u8) {
    emit_rex_rr(out, x, src, dst, false);
    out.extend_from_slice(&[0x0F, 0xA5]);
    emit_modrm_rr(out, src, dst);
}

#[inline]
pub fn shrd_imm(out: &mut Vec<u8>, x: bool, dst: u8, src: u8, count: u8) {
    emit_rex_rr(out, x, src, dst, false);
    out.extend_from_slice(&[0x0F, 0xAC]);
    emit_modrm_rr(out, src, dst);
    out.push(count);
}

#[inline]
pub fn shrd_cl(out: &mut Vec<u8>, x: bool, dst: u8, src: u8) {
    emit_rex_rr(out, x, src, dst, false);
    out.extend_from_slice(&[0x0F, 0xAD]);
    emit_modrm_rr(out, src, dst);
}

#[inline]
pub fn bsf(out: &mut Vec<u8>, x: bool, dst: u8, src: u8) {
    emit_rex_rr(out, x, dst, src, false);
    out.extend_from_slice(&[0x0F, 0xBC]);
    emit_modrm_rr(out, dst, src);
}

#[inline]
pub fn bsr(out: &mut Vec<u8>, x: bool, dst: u8, src: u8) {
    emit_rex_rr(out, x, dst, src, false);
    out.extend_from_slice(&[0x0F, 0xBD]);
    emit_modrm_rr(out, dst, src);
}

#[inline]
pub fn bswap(out: &mut Vec<u8>, x: bool, dst: u8) {
    emit_rex_rr(out, x, 0, dst, false);
    out.push(0x0F);
    out.push(0xC8 | (dst & 7));
}

/// Optional POPCNT (only emit on targets where rustc enables POPCNT).
#[inline]
pub fn popcnt(out: &mut Vec<u8>, x: bool, dst: u8, src: u8) {
    out.push(0xF3);
    emit_rex_rr(out, x, dst, src, false);
    out.extend_from_slice(&[0x0F, 0xB8]);
    emit_modrm_rr(out, dst, src);
}

#[inline]
pub fn setcc(out: &mut Vec<u8>, cc: Cc, dst: u8) {
    emit_rex_rr(out, false, 0, dst, need_rex8(dst));
    out.push(0x0F);
    out.push(0x90 | cc as u8);
    emit_modrm_rr(out, 0, dst);
}

#[inline]
pub fn cmovcc(out: &mut Vec<u8>, cc: Cc, x: bool, dst: u8, src: u8) {
    emit_rex_rr(out, x, dst, src, false);
    out.push(0x0F);
    out.push(0x40 | cc as u8);
    emit_modrm_rr(out, dst, src);
}

#[inline]
pub fn cmovcc_rm(out: &mut Vec<u8>, cc: Cc, x: bool, dst: u8, mem: Mem) {
    emit_rex_mem(out, x, dst, mem, false);
    out.push(0x0F);
    out.push(0x40 | cc as u8);
    emit_modrm_mem(out, dst, mem);
}

// ---------------------------------------------------------------- Atomics (TSO / LOCK)

/// `xchg [mem], reg` (implicitly locked on x86-64).
#[inline]
pub fn xchg_mr(out: &mut Vec<u8>, w: Width, mem: Mem, reg: u8) {
    if w == Width::B16 { out.push(0x66); }
    emit_rex_mem(out, w == Width::B64, reg, mem, w == Width::B8 && need_rex8(reg));
    out.push(if w == Width::B8 { 0x86 } else { 0x87 });
    emit_modrm_mem(out, reg, mem);
}

/// `lock xadd [mem], reg`.
#[inline]
pub fn lock_xadd_mr(out: &mut Vec<u8>, w: Width, mem: Mem, reg: u8) {
    out.push(0xF0);
    if w == Width::B16 { out.push(0x66); }
    emit_rex_mem(out, w == Width::B64, reg, mem, w == Width::B8 && need_rex8(reg));
    out.push(0x0F);
    out.push(if w == Width::B8 { 0xC0 } else { 0xC1 });
    emit_modrm_mem(out, reg, mem);
}

/// `lock cmpxchg [mem], src` (compares `[mem]` against `al`/`ax`/`eax`/`rax`, swaps in `src`).
#[inline]
pub fn lock_cmpxchg_mr(out: &mut Vec<u8>, w: Width, mem: Mem, src: u8) {
    out.push(0xF0);
    if w == Width::B16 { out.push(0x66); }
    emit_rex_mem(out, w == Width::B64, src, mem, w == Width::B8 && need_rex8(src));
    out.push(0x0F);
    out.push(if w == Width::B8 { 0xB0 } else { 0xB1 });
    emit_modrm_mem(out, src, mem);
}

/// `lock <op> [mem], reg` (for `Add`/`Sub`/`And`/`Or`/`Xor` when old value is unused).
#[inline]
pub fn lock_alu_mr(out: &mut Vec<u8>, op: Alu, w: Width, mem: Mem, reg: u8) {
    debug_assert!(op != Alu::Cmp);
    out.push(0xF0);
    if w == Width::B16 { out.push(0x66); }
    emit_rex_mem(out, w == Width::B64, reg, mem, w == Width::B8 && need_rex8(reg));
    out.push((op as u8) << 3 | u8::from(w != Width::B8));
    emit_modrm_mem(out, reg, mem);
}

// ---------------------------------------------------------------- SSE2 scalar FP & conversions

#[inline]
fn sse_rr(out: &mut Vec<u8>, prefix: u8, w: bool, op: u8, reg: u8, rm: u8) {
    if prefix != 0 { out.push(prefix); }
    emit_rex_rr(out, w, reg, rm, false);
    out.push(0x0F);
    out.push(op);
    emit_modrm_rr(out, reg, rm);
}

#[inline]
fn sse_rm(out: &mut Vec<u8>, prefix: u8, w: bool, op: u8, reg: u8, mem: Mem) {
    if prefix != 0 { out.push(prefix); }
    emit_rex_mem(out, w, reg, mem, false);
    out.push(0x0F);
    out.push(op);
    emit_modrm_mem(out, reg, mem);
}

/// Scalar FP binary ops (`single = false` for `f64`/`sd`, `true` for `f32`/`ss`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum FpOp {
    Add = 0x58,
    Sub = 0x5C,
    Mul = 0x59,
    Div = 0x5E,
    Sqrt = 0x51,
    Min = 0x5D,
    Max = 0x5F,
}

#[inline]
pub fn fp_rr(out: &mut Vec<u8>, op: FpOp, single: bool, dst: u8, src: u8) {
    sse_rr(out, if single { 0xF3 } else { 0xF2 }, false, op as u8, dst, src);
}

#[inline]
pub fn fp_rm(out: &mut Vec<u8>, op: FpOp, single: bool, dst: u8, mem: Mem) {
    sse_rm(out, if single { 0xF3 } else { 0xF2 }, false, op as u8, dst, mem);
}

/// Packed SSE/SSE2 FP ops (`single = false` for 2xf64 `pd`, `true` for 4xf32 `ps`).
#[inline]
pub fn fp_vec_rr(out: &mut Vec<u8>, op: FpOp, single: bool, dst: u8, src: u8) {
    sse_rr(out, if single { 0 } else { 0x66 }, false, op as u8, dst, src);
}

/// The lower halves of both, one number of each after the other.
#[inline]
pub fn unpcklps(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0, false, 0x14, dst, src); }
#[inline]
pub fn unpcklpd(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x14, dst, src); }
/// Loads the upper half and keeps the lower one.
#[inline]
pub fn movhpd_rm(out: &mut Vec<u8>, dst: u8, mem: Mem) { sse_rm(out, 0x66, false, 0x16, dst, mem); }
/// The upper halves of both.
#[inline]
pub fn unpckhpd(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x15, dst, src); }

#[inline]
pub fn ucomisd(out: &mut Vec<u8>, a: u8, b: u8) { sse_rr(out, 0x66, false, 0x2E, a, b); }
#[inline]
pub fn ucomisd_rm(out: &mut Vec<u8>, a: u8, mem: Mem) { sse_rm(out, 0x66, false, 0x2E, a, mem); }
#[inline]
pub fn ucomiss(out: &mut Vec<u8>, a: u8, b: u8) { sse_rr(out, 0, false, 0x2E, a, b); }
#[inline]
pub fn ucomiss_rm(out: &mut Vec<u8>, a: u8, mem: Mem) { sse_rm(out, 0, false, 0x2E, a, mem); }

#[inline]
pub fn movsd_rr(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0xF2, false, 0x10, dst, src); }
#[inline]
pub fn movsd_rm(out: &mut Vec<u8>, dst: u8, mem: Mem) { sse_rm(out, 0xF2, false, 0x10, dst, mem); }
#[inline]
pub fn movsd_mr(out: &mut Vec<u8>, mem: Mem, src: u8) { sse_rm(out, 0xF2, false, 0x11, src, mem); }

#[inline]
pub fn movss_rr(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0xF3, false, 0x10, dst, src); }
#[inline]
pub fn movss_rm(out: &mut Vec<u8>, dst: u8, mem: Mem) { sse_rm(out, 0xF3, false, 0x10, dst, mem); }
#[inline]
pub fn movss_mr(out: &mut Vec<u8>, mem: Mem, src: u8) { sse_rm(out, 0xF3, false, 0x11, src, mem); }

/// Copies the whole register: `movsd` between registers keeps the upper half of `dst` and so waits
/// for its old value, which chains loops that have nothing to do with each other.
#[inline]
pub fn movaps_rr(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0, false, 0x28, dst, src); }
#[inline]
pub fn movapd_rr(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x28, dst, src); }

/// `movq xmm, gpr64` / `movd xmm, gpr32`.
#[inline]
pub fn mov_xg(out: &mut Vec<u8>, x: bool, dst_xmm: u8, src_gpr: u8) {
    sse_rr(out, 0x66, x, 0x6E, dst_xmm, src_gpr);
}

/// `movq gpr64, xmm` / `movd gpr32, xmm`.
#[inline]
pub fn mov_gx(out: &mut Vec<u8>, x: bool, dst_gpr: u8, src_xmm: u8) {
    sse_rr(out, 0x66, x, 0x7E, src_xmm, dst_gpr);
}

#[inline]
pub fn cvtsi2fp(out: &mut Vec<u8>, single: bool, x: bool, dst_xmm: u8, src_gpr: u8) {
    sse_rr(out, if single { 0xF3 } else { 0xF2 }, x, 0x2A, dst_xmm, src_gpr);
}

#[inline]
pub fn cvttfp2si(out: &mut Vec<u8>, single: bool, x: bool, dst_gpr: u8, src_xmm: u8) {
    sse_rr(out, if single { 0xF3 } else { 0xF2 }, x, 0x2C, dst_gpr, src_xmm);
}

#[inline]
pub fn cvtsd2ss(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0xF2, false, 0x5A, dst, src); }
#[inline]
pub fn cvtss2sd(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0xF3, false, 0x5A, dst, src); }

#[inline]
pub fn xorpd_rr(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x57, dst, src); }
#[inline]
pub fn xorpd_rm(out: &mut Vec<u8>, dst: u8, mem: Mem) { sse_rm(out, 0x66, false, 0x57, dst, mem); }
#[inline]
pub fn andpd_rr(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x54, dst, src); }
#[inline]
pub fn andpd_rm(out: &mut Vec<u8>, dst: u8, mem: Mem) { sse_rm(out, 0x66, false, 0x54, dst, mem); }
#[inline]
pub fn xorps_rr(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0, false, 0x57, dst, src); }
#[inline]
pub fn xorps_rm(out: &mut Vec<u8>, dst: u8, mem: Mem) { sse_rm(out, 0, false, 0x57, dst, mem); }
#[inline]
pub fn andps_rr(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0, false, 0x54, dst, src); }
#[inline]
pub fn andps_rm(out: &mut Vec<u8>, dst: u8, mem: Mem) { sse_rm(out, 0, false, 0x54, dst, mem); }

/// Optional SSE4.1 `roundsd` / `roundss` (only when target has SSE4.1).
/// `mode`: 0x09 = floor, 0x0A = ceil, 0x0B = trunc (with inexact suppressed).
#[inline]
pub fn roundfp(out: &mut Vec<u8>, single: bool, dst: u8, src: u8, mode: u8) {
    out.push(0x66);
    emit_rex_rr(out, false, dst, src, false);
    out.extend_from_slice(&[0x0F, 0x3A, if single { 0x0A } else { 0x0B }]);
    emit_modrm_rr(out, dst, src);
    out.push(mode);
}

// ---------------------------------------------------------------- SSE2 128-bit vector / packet ops

#[inline]
pub fn movdqu_rm(out: &mut Vec<u8>, dst: u8, mem: Mem) { sse_rm(out, 0xF3, false, 0x6F, dst, mem); }
#[inline]
pub fn movdqu_mr(out: &mut Vec<u8>, mem: Mem, src: u8) { sse_rm(out, 0xF3, false, 0x7F, src, mem); }
#[inline]
pub fn movdqa_rr(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x6F, dst, src); }
#[inline]
pub fn movdqa_rm(out: &mut Vec<u8>, dst: u8, mem: Mem) { sse_rm(out, 0x66, false, 0x6F, dst, mem); }
#[inline]
pub fn movdqa_mr(out: &mut Vec<u8>, mem: Mem, src: u8) { sse_rm(out, 0x66, false, 0x7F, src, mem); }

#[inline]
pub fn pxor(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xEF, dst, src); }
#[inline]
pub fn pand(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xDB, dst, src); }
#[inline]
pub fn pandn(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xDF, dst, src); }
#[inline]
pub fn por(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xEB, dst, src); }

#[inline]
pub fn paddb(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xFC, dst, src); }
#[inline]
pub fn paddw(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xFD, dst, src); }
#[inline]
pub fn paddd(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xFE, dst, src); }
#[inline]
pub fn paddq(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xD4, dst, src); }

#[inline]
pub fn psubb(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xF8, dst, src); }
#[inline]
pub fn psubw(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xF9, dst, src); }
#[inline]
pub fn psubd(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xFA, dst, src); }
#[inline]
pub fn psubq(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xFB, dst, src); }

#[inline]
pub fn pmaddwd(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xF5, dst, src); }
pub fn psadbw(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xF6, dst, src); }

#[inline]
pub fn pcmpeqb(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x74, dst, src); }
#[inline]
pub fn pcmpeqw(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x75, dst, src); }
#[inline]
pub fn pcmpeqd(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x76, dst, src); }

#[inline]
pub fn pcmpgtb(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x64, dst, src); }
#[inline]
pub fn pcmpgtw(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x65, dst, src); }
#[inline]
pub fn pcmpgtd(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x66, dst, src); }

#[inline]
pub fn pmovmskb(out: &mut Vec<u8>, dst_gpr: u8, src_xmm: u8) {
    sse_rr(out, 0x66, false, 0xD7, dst_gpr, src_xmm);
}

#[inline]
pub fn pshufd(out: &mut Vec<u8>, dst: u8, src: u8, imm: u8) {
    sse_rr(out, 0x66, false, 0x70, dst, src);
    out.push(imm);
}

#[inline]
pub fn punpcklbw(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x60, dst, src); }
#[inline]
pub fn punpckhbw(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x68, dst, src); }
#[inline]
pub fn punpcklwd(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x61, dst, src); }
#[inline]
pub fn punpckhwd(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x69, dst, src); }
#[inline]
pub fn punpckldq(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x62, dst, src); }
#[inline]
pub fn punpckhdq(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x6A, dst, src); }
#[inline]
pub fn punpcklqdq(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x6C, dst, src); }
#[inline]
pub fn punpckhqdq(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0x6D, dst, src); }

#[inline]
pub fn psrldq(out: &mut Vec<u8>, dst: u8, bytes: u8) {
    sse_rr(out, 0x66, false, 0x73, 3, dst);
    out.push(bytes);
}

#[inline]
pub fn pslldq(out: &mut Vec<u8>, dst: u8, bytes: u8) {
    sse_rr(out, 0x66, false, 0x73, 7, dst);
    out.push(bytes);
}

#[inline]
pub fn psrad_imm(out: &mut Vec<u8>, dst: u8, bits: u8) {
    sse_rr(out, 0x66, false, 0x72, 4, dst);
    out.push(bits);
}

#[inline]
pub fn psrld_imm(out: &mut Vec<u8>, dst: u8, bits: u8) {
    sse_rr(out, 0x66, false, 0x72, 2, dst);
    out.push(bits);
}

#[inline]
pub fn pslld_imm(out: &mut Vec<u8>, dst: u8, bits: u8) {
    sse_rr(out, 0x66, false, 0x72, 6, dst);
    out.push(bits);
}

#[inline]
pub fn psrlq_imm(out: &mut Vec<u8>, dst: u8, bits: u8) {
    sse_rr(out, 0x66, false, 0x73, 2, dst);
    out.push(bits);
}

#[inline]
pub fn psllq_imm(out: &mut Vec<u8>, dst: u8, bits: u8) {
    sse_rr(out, 0x66, false, 0x73, 6, dst);
    out.push(bits);
}

#[inline]
pub fn psrlw_imm(out: &mut Vec<u8>, dst: u8, bits: u8) {
    sse_rr(out, 0x66, false, 0x71, 2, dst);
    out.push(bits);
}

#[inline]
pub fn psllw_imm(out: &mut Vec<u8>, dst: u8, bits: u8) {
    sse_rr(out, 0x66, false, 0x71, 6, dst);
    out.push(bits);
}

#[inline]
pub fn psraw_imm(out: &mut Vec<u8>, dst: u8, bits: u8) {
    sse_rr(out, 0x66, false, 0x71, 4, dst);
    out.push(bits);
}

#[inline]
pub fn pmullw(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xD5, dst, src); }
#[inline]
pub fn pmuludq(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xF4, dst, src); }
#[inline]
pub fn pminub(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xDA, dst, src); }
#[inline]
pub fn pmaxub(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xDE, dst, src); }
#[inline]
pub fn pminsw(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xEA, dst, src); }
#[inline]
pub fn pmaxsw(out: &mut Vec<u8>, dst: u8, src: u8) { sse_rr(out, 0x66, false, 0xEE, dst, src); }

#[inline]
pub fn pshuflw(out: &mut Vec<u8>, dst: u8, src: u8, imm: u8) {
    sse_rr(out, 0xF2, false, 0x70, dst, src);
    out.push(imm);
}

#[inline]
pub fn shufps(out: &mut Vec<u8>, dst: u8, src: u8, imm: u8) {
    sse_rr(out, 0, false, 0xC6, dst, src);
    out.push(imm);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    const N64: [&str; 16] = ["rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15"];
    const N32: [&str; 16] = ["eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi", "r8d", "r9d", "r10d", "r11d", "r12d", "r13d", "r14d", "r15d"];
    const N16: [&str; 16] = ["ax", "cx", "dx", "bx", "sp", "bp", "si", "di", "r8w", "r9w", "r10w", "r11w", "r12w", "r13w", "r14w", "r15w"];
    const N8: [&str; 16] = ["al", "cl", "dl", "bl", "spl", "bpl", "sil", "dil", "r8b", "r9b", "r10b", "r11b", "r12b", "r13b", "r14b", "r15b"];
    const NXMM: [&str; 16] = ["xmm0", "xmm1", "xmm2", "xmm3", "xmm4", "xmm5", "xmm6", "xmm7", "xmm8", "xmm9", "xmm10", "xmm11", "xmm12", "xmm13", "xmm14", "xmm15"];
    const CC: [(Cc, &str); 16] = [
        (Cc::O, "o"), (Cc::NO, "no"), (Cc::B, "b"), (Cc::AE, "ae"),
        (Cc::E, "e"), (Cc::NE, "ne"), (Cc::BE, "be"), (Cc::A, "a"),
        (Cc::S, "s"), (Cc::NS, "ns"), (Cc::P, "p"), (Cc::NP, "np"),
        (Cc::L, "l"), (Cc::GE, "ge"), (Cc::LE, "le"), (Cc::G, "g"),
    ];
    const ALU: [(Alu, &str); 8] = [
        (Alu::Add, "add"), (Alu::Or, "or"), (Alu::Adc, "adc"), (Alu::Sbb, "sbb"),
        (Alu::And, "and"), (Alu::Sub, "sub"), (Alu::Xor, "xor"), (Alu::Cmp, "cmp"),
    ];
    const SHIFT: [(Shift, &str); 5] = [
        (Shift::Rol, "rol"), (Shift::Ror, "ror"), (Shift::Shl, "shl"), (Shift::Shr, "shr"), (Shift::Sar, "sar"),
    ];

    fn fmt_disp(disp: i32) -> String {
        if disp == 0 {
            String::new()
        } else if disp > 0 {
            format!(" + {disp}")
        } else {
            format!(" - {}", -(disp as i64))
        }
    }

    fn fmt_mem(m: Mem) -> String {
        match m {
            Mem::Base { base, disp } => format!("[{}{}]", N64[base as usize], fmt_disp(disp)),
            Mem::Index { base, index, scale, disp } => {
                let s = 1u32 << scale;
                format!("[{} + {}*{s}{}]", N64[base as usize], N64[index as usize], fmt_disp(disp))
            }
            Mem::RipRel(disp) => format!("[rip{}]", fmt_disp(disp)),
        }
    }

    /// Assembles Intel-syntax x86-64 instructions into raw `.text` bytes, or returns `None`
    /// on hosts without an x86-64 assembler (e.g. Linux ARM64 without cross-binutils).
    fn assemble_x64(body: &str) -> Option<Vec<u8>> {
        static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let id = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("pon-x64-enc-{}-{id}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (src, obj, bin) = (dir.join("t.s"), dir.join("t.o"), dir.join("t.bin"));
        let full = format!(".intel_syntax noprefix\n.text\n{body}\n");
        std::fs::write(&src, full).unwrap();

        let bytes = if cfg!(target_os = "macos") {
            let out = Command::new("clang")
                .args(["-x", "assembler", "-target", "x86_64-apple-darwin", "-c"])
                .arg(&src)
                .arg("-o")
                .arg(&obj)
                .output()
                .ok()?;
            assert!(out.status.success(), "clang failed:\n{}", String::from_utf8_lossy(&out.stderr));
            let dump = Command::new("otool").args(["-t", "-X"]).arg(&obj).output().unwrap();
            assert!(dump.status.success());
            let mut out_bytes = Vec::new();
            for line in String::from_utf8(dump.stdout).unwrap().lines() {
                for tok in line.split_whitespace().skip(1) {
                    out_bytes.push(u8::from_str_radix(tok, 16).unwrap());
                }
            }
            out_bytes
        } else if cfg!(target_arch = "x86_64") {
            let out = Command::new("as").args(["--64", "-o"]).arg(&obj).arg(&src).output().ok()?;
            assert!(out.status.success(), "as failed:\n{}", String::from_utf8_lossy(&out.stderr));
            let cp = Command::new("objcopy").args(["-O", "binary", "-j", ".text"]).arg(&obj).arg(&bin).output().unwrap();
            assert!(cp.status.success(), "objcopy failed:\n{}", String::from_utf8_lossy(&cp.stderr));
            std::fs::read(&bin).unwrap()
        } else {
            let _ = std::fs::remove_dir_all(&dir);
            return None;
        };

        let _ = std::fs::remove_dir_all(&dir);
        Some(bytes)
    }

    struct Checker {
        ours: Vec<u8>,
        asm: String,
        spans: Vec<(usize, usize, String)>,
    }

    impl Checker {
        fn new() -> Self { Self { ours: Vec::new(), asm: String::new(), spans: Vec::new() } }

        fn add(&mut self, text: String, emit: impl FnOnce(&mut Vec<u8>)) {
            let start = self.ours.len();
            emit(&mut self.ours);
            let end = self.ours.len();
            assert!(end > start, "emitted 0 bytes for `{text}`");
            self.asm.push_str(&text);
            self.asm.push('\n');
            self.spans.push((start, end, text));
        }

        fn verify(self) {
            let Some(theirs) = assemble_x64(&self.asm) else { return };
            if self.ours == theirs {
                return;
            }
            // Locate any differing instruction; allow only legacy prefix commutation
            // `F0 66` (Intel SDM / GNU as) <-> `66 F0` (LLVM MC / clang) on 16-bit LOCK ops.
            let all_ok = self.ours.len() == theirs.len();
            for (idx, (start, end, text)) in self.spans.iter().enumerate() {
                let ours_slice = &self.ours[*start..*end];
                let theirs_slice = theirs.get(*start..*end);
                let legacy_lock16_swap = theirs_slice.is_some_and(|t| {
                    ours_slice.len() >= 2
                        && t.len() == ours_slice.len()
                        && ours_slice[0] == 0xF0
                        && ours_slice[1] == 0x66
                        && t[0] == 0x66
                        && t[1] == 0xF0
                        && ours_slice[2..] == t[2..]
                });
                if theirs_slice != Some(ours_slice) && !legacy_lock16_swap {
                    let single = assemble_x64(text).unwrap_or_default();
                    panic!(
                        "mismatch at instruction #{idx} (`{text}`):\n  ours:   {:02x?}\n  theirs: {:02x?}\n  stream: {:02x?}",
                        ours_slice,
                        single,
                        theirs.get(*start..(*start + 15).min(theirs.len())).unwrap_or(&[])
                    );
                }
            }
            assert!(all_ok, "length mismatch: ours {} bytes, assembler {} bytes", self.ours.len(), theirs.len());
        }
    }

    #[test]
    fn matches_system_assembler_register_pairs_and_sizes() {
        let mut c = Checker::new();
        // All 16x16 register pairs across 64/32/16/8-bit ops.
        for dst in 0..16u8 {
            for src in 0..16u8 {
                let (d64, s64) = (N64[dst as usize], N64[src as usize]);
                let (d32, s32) = (N32[dst as usize], N32[src as usize]);
                let (d16, s16) = (N16[dst as usize], N16[src as usize]);
                let (d8, s8) = (N8[dst as usize], N8[src as usize]);
                c.add(format!("mov {d64}, {s64}"), |o| mov_rr(o, true, dst, src));
                c.add(format!("mov {d32}, {s32}"), |o| mov_rr(o, false, dst, src));
                c.add(format!("add {d64}, {s64}"), |o| alu_rr(o, Alu::Add, true, dst, src));
                c.add(format!("sub {d32}, {s32}"), |o| alu_rr(o, Alu::Sub, false, dst, src));
                c.add(format!("cmp {d8}, {s8}"), |o| alu8_rr(o, Alu::Cmp, dst, src));
                c.add(format!("add {d16}, {s16}"), |o| alu16_rr(o, Alu::Add, dst, src));
                c.add(format!("movzx {d32}, {s8}"), |o| movzx_rr8(o, dst, src));
                c.add(format!("movsx {d64}, {s8}"), |o| movsx_rr8(o, true, dst, src));
                c.add(format!("movsx {d32}, {s16}"), |o| movsx_rr16(o, false, dst, src));
                c.add(format!("movsxd {d64}, {s32}"), |o| movsxd_rr(o, dst, src));
                c.add(format!("imul {d64}, {s64}"), |o| imul_rr(o, true, dst, src));
                c.add(format!("test {d8}, {s8}"), |o| test8_rr(o, dst, src));
                c.add(format!("cmovl {d64}, {s64}"), |o| cmovcc(o, Cc::L, true, dst, src));
                c.add(format!("movsd {}, {}", NXMM[dst as usize], NXMM[src as usize]), |o| movsd_rr(o, dst, src));
                c.add(format!("movaps {}, {}", NXMM[dst as usize], NXMM[src as usize]), |o| movaps_rr(o, dst, src));
                c.add(format!("addsd {}, {}", NXMM[dst as usize], NXMM[src as usize]), |o| fp_rr(o, FpOp::Add, false, dst, src));
                c.add(format!("ucomisd {}, {}", NXMM[dst as usize], NXMM[src as usize]), |o| ucomisd(o, dst, src));
                c.add(format!("paddd {}, {}", NXMM[dst as usize], NXMM[src as usize]), |o| paddd(o, dst, src));
            }
        }
        c.verify();
    }

    #[test]
    fn matches_system_assembler_addressing_and_sib_edges() {
        let mut c = Checker::new();
        // Every base register (especially RSP/R12 SIB and RBP/R13 disp8) at all displacement borders.
        let disps = [0, 1, -1, 127, -128, 128, -129, 0x7FFF_FFFF, i32::MIN];
        for base in 0..16u8 {
            for &disp in &disps {
                let m = Mem::base(base, disp);
                let ms = fmt_mem(m);
                let r = (base + 3) & 15;
                c.add(format!("mov {}, qword ptr {ms}", N64[r as usize]), |o| mov_rm(o, true, r, m));
                c.add(format!("mov {}, dword ptr {ms}", N32[r as usize]), |o| mov_rm(o, false, r, m));
                c.add(format!("mov qword ptr {ms}, {}", N64[r as usize]), |o| mov_mr(o, true, m, r));
                c.add(format!("mov dword ptr {ms}, {}", N32[r as usize]), |o| mov_mr(o, false, m, r));
                c.add(format!("mov byte ptr {ms}, {}", N8[r as usize]), |o| mov_mr8(o, m, r));
                c.add(format!("mov word ptr {ms}, {}", N16[r as usize]), |o| mov_mr16(o, m, r));
                c.add(format!("lea {}, {ms}", N64[r as usize]), |o| lea(o, true, r, m));
                c.add(format!("movzx {}, byte ptr {ms}", N32[r as usize]), |o| movzx_rm8(o, r, m));
                c.add(format!("movzx {}, word ptr {ms}", N32[r as usize]), |o| movzx_rm16(o, r, m));
                c.add(format!("movsx {}, byte ptr {ms}", N64[r as usize]), |o| movsx_rm8(o, true, r, m));
                c.add(format!("movsx {}, word ptr {ms}", N64[r as usize]), |o| movsx_rm16(o, true, r, m));
                c.add(format!("movsxd {}, dword ptr {ms}", N64[r as usize]), |o| movsxd_rm(o, r, m));
                c.add(format!("movsd {}, qword ptr {ms}", NXMM[r as usize]), |o| movsd_rm(o, r, m));
                c.add(format!("movdqu xmmword ptr {ms}, {}", NXMM[r as usize]), |o| movdqu_mr(o, m, r));
            }
        }
        // SIB index combinations: all bases x all valid indices (including RBP/R12/R13) x all 4 scales.
        for base in [RAX, RSP, RBP, R8, R12, R13] {
            for index in 0..16u8 {
                if index == RSP { continue; }
                for scale in 0..4u8 {
                    for &disp in &[0, -128, 127, 128] {
                        let m = Mem::index(base, index, scale, disp);
                        let ms = fmt_mem(m);
                        let dst = (base ^ index) & 15;
                        c.add(format!("lea {}, {ms}", N64[dst as usize]), |o| lea(o, true, dst, m));
                        c.add(format!("mov {}, qword ptr {ms}", N64[dst as usize]), |o| mov_rm(o, true, dst, m));
                    }
                }
            }
        }
        // RIP-relative addressing across all 16 GPRs & XMMs (displacements 0, +/-128, large).
        // Note: on Mach-O, `clang` emits relocations for symbolic RIP refs, while numeric `[rip + N]`
        // encodes the exact 4-byte displacement directly without a relocation.
        for r in 0..16u8 {
            for &disp in &[0, 4, -4, 127, -128, 0x1234_5678, -0x1234_5678] {
                let m = Mem::rip(disp);
                let ms = fmt_mem(m);
                c.add(format!("lea {}, {ms}", N64[r as usize]), |o| lea(o, true, r, m));
                c.add(format!("mov {}, qword ptr {ms}", N64[r as usize]), |o| mov_rm(o, true, r, m));
                c.add(format!("movsd {}, qword ptr {ms}", NXMM[r as usize]), |o| movsd_rm(o, r, m));
            }
        }
        c.verify();
    }

    #[test]
    fn matches_system_assembler_all_opcodes_and_borders() {
        let mut c = Checker::new();
        // Control & misc
        c.add("ret".into(), ret);
        c.add("nop".into(), nop);
        c.add("ud2".into(), ud2);
        c.add("int3".into(), int3);
        c.add("mfence".into(), mfence);
        c.add("pause".into(), pause);
        c.add("cwd".into(), cwd);
        c.add("cdq".into(), cdq);
        c.add("cqo".into(), cqo);
        c.add("rep movsb".into(), rep_movsb);
        c.add("rep stosb".into(), rep_stosb);

        for r in 0..16u8 {
            c.add(format!("push {}", N64[r as usize]), |o| push(o, r));
            c.add(format!("pop {}", N64[r as usize]), |o| pop(o, r));
            c.add(format!("call {}", N64[r as usize]), |o| call_reg(o, r));
            c.add(format!("jmp {}", N64[r as usize]), |o| jmp_reg(o, r));
            c.add(format!("bswap {}", N64[r as usize]), |o| bswap(o, true, r));
            c.add(format!("bswap {}", N32[r as usize]), |o| bswap(o, false, r));
            c.add(format!("neg {}", N64[r as usize]), |o| neg(o, true, r));
            c.add(format!("neg {}", N32[r as usize]), |o| neg(o, false, r));
            c.add(format!("neg {}", N16[r as usize]), |o| neg16(o, r));
            c.add(format!("neg {}", N8[r as usize]), |o| neg8(o, r));
            c.add(format!("not {}", N64[r as usize]), |o| not(o, true, r));
            c.add(format!("mul {}", N64[r as usize]), |o| mul1(o, true, r));
            c.add(format!("imul {}", N64[r as usize]), |o| imul1(o, true, r));
            c.add(format!("mul {}", N8[r as usize]), |o| mul8(o, r));
            c.add(format!("imul {}", N8[r as usize]), |o| imul8(o, r));
            c.add(format!("mul {}", N16[r as usize]), |o| mul16(o, r));
            c.add(format!("imul {}", N16[r as usize]), |o| imul16(o, r));
            c.add(format!("div {}", N64[r as usize]), |o| div(o, true, r));
            c.add(format!("idiv {}", N32[r as usize]), |o| idiv(o, false, r));
        }

        // Conditions: setcc (all 16 regs including spl..dil) & cmovcc
        for (cc, name) in CC {
            for r in [RAX, RBX, RSP, RBP, RSI, RDI, R8, R15] {
                c.add(format!("set{name} {}", N8[r as usize]), |o| setcc(o, cc, r));
            }
            c.add(format!("cmov{name} r9, r12"), |o| cmovcc(o, cc, true, R9, R12));
            c.add(format!("cmov{name} eax, dword ptr [rsp + 16]"), |o| cmovcc_rm(o, cc, false, RAX, Mem::base(RSP, 16)));
        }

        // ALU immediates at borders (including RAX short form vs other regs)
        for (op, name) in ALU {
            for r in [RAX, RBX, RBP, R12, R15] {
                for imm in [0, 1, -1, 127, -128, 128, -129, 0x7FFF_FFFF, i32::MIN] {
                    c.add(format!("{name} {}, {imm}", N64[r as usize]), |o| alu_ri(o, op, true, r, imm));
                    c.add(format!("{name} {}, {imm}", N32[r as usize]), |o| alu_ri(o, op, false, r, imm));
                }
                for imm8 in [0i8, 1, -1, 127, -128] {
                    c.add(format!("{name} {}, {imm8}", N8[r as usize]), |o| alu8_ri(o, op, r, imm8));
                }
                for imm16 in [0i16, 1, -1, 127, -128, 128, -129, 32767, -32768] {
                    c.add(format!("{name} {}, {imm16}", N16[r as usize]), |o| alu16_ri(o, op, r, imm16));
                }
            }
            let m = Mem::base(R12, 24);
            c.add(format!("{name} r10, qword ptr [r12 + 24]"), |o| alu_rm(o, op, true, R10, m));
            c.add(format!("{name} qword ptr [r12 + 24], r10"), |o| alu_mr(o, op, true, m, R10));
            c.add(format!("{name} qword ptr [r12 + 24], 127"), |o| alu_mi(o, op, true, m, 127));
            for r in [RAX, RBX, RSP, RBP, RSI, RDI, R8, R15] {
                for (b, m) in [("rdi + 1", Mem::base(RDI, 1)), ("r9 + rbx*2 - 200", Mem::index(R9, RBX, 1, -200))] {
                    c.add(format!("{name} {}, byte ptr [{b}]", N8[r as usize]), |o| alu8_rm(o, op, r, m));
                    c.add(format!("{name} {}, word ptr [{b}]", N16[r as usize]), |o| alu16_rm(o, op, r, m));
                    c.add(format!("{name} byte ptr [{b}], -128"), |o| alu8_mi(o, op, m, -128));
                    c.add(format!("{name} word ptr [{b}], -128"), |o| alu16_mi8(o, op, m, -128));
                }
            }
            c.add(format!("{name} qword ptr [r12 + 24], 128"), |o| alu_mi(o, op, true, m, 128));
        }

        // Test & imul immediates & mov immediates
        c.add("imul r9, qword ptr [rsp + 8]".into(), |o| imul_rm(o, true, R9, Mem::base(RSP, 8)));
        c.add("movzx r10d, r11w".into(), |o| movzx_rr16(o, R10, R11));
        c.add("test r9, r14".into(), |o| test_rr(o, true, R9, R14));
        c.add("test eax, esi".into(), |o| test_rr(o, false, RAX, RSI));
        for r in [RAX, RSI, R11] {
            for imm in [0, 1, -1, 127, -128, 128, 0x1234_5678, i32::MIN] {
                c.add(format!("test {}, {imm}", N64[r as usize]), |o| test_ri(o, true, r, imm));
                c.add(format!("imul {}, r13, {imm}", N64[r as usize]), |o| imul_rri(o, true, r, R13, imm));
            }
            c.add(format!("test {}, 255", N8[r as usize]), |o| test8_ri(o, r, 0xFF));
            c.add(format!("movabs {}, 0x0123456789abcdef", N64[r as usize]), |o| mov_imm64(o, r, 0x0123_4567_89AB_CDEF));
            c.add(format!("mov {}, -129", N64[r as usize]), |o| mov_imm32(o, true, r, -129));
            c.add(format!("mov {}, 305419896", N32[r as usize]), |o| mov_imm32(o, false, r, 0x1234_5678));
        }

        // Memory immediate stores & indirect call/jmp
        let m = Mem::base(RSP, 8);
        c.add("mov qword ptr [rsp + 8], -42".into(), |o| mov_mi(o, true, m, -42));
        c.add("mov dword ptr [rsp + 8], 1000".into(), |o| mov_mi(o, false, m, 1000));
        c.add("mov word ptr [rsp + 8], -7".into(), |o| mov_mi16(o, m, -7));
        c.add("mov byte ptr [rsp + 8], 127".into(), |o| mov_mi8(o, m, 127));
        c.add("call qword ptr [rsp + 8]".into(), |o| call_mem(o, m));
        c.add("jmp qword ptr [rsp + 8]".into(), |o| jmp_mem(o, m));

        // Shifts, rotates, double shifts, bit scans, popcnt
        for (op, name) in SHIFT {
            for r in [RAX, RSI, R14] {
                c.add(format!("{name} {}, cl", N64[r as usize]), |o| shift_cl(o, op, true, r));
                c.add(format!("{name} {}, cl", N32[r as usize]), |o| shift_cl(o, op, false, r));
                c.add(format!("{name} {}, cl", N16[r as usize]), |o| shift16_cl(o, op, r));
                c.add(format!("{name} {}, cl", N8[r as usize]), |o| shift8_cl(o, op, r));
                for cnt in [1u8, 7, 31] {
                    c.add(format!("{name} {}, {cnt}", N64[r as usize]), |o| shift_imm(o, op, true, r, cnt));
                    c.add(format!("{name} {}, {cnt}", N32[r as usize]), |o| shift_imm(o, op, false, r, cnt));
                }
                c.add(format!("{name} {}, 1", N16[r as usize]), |o| shift16_imm(o, op, r, 1));
                c.add(format!("{name} {}, 8", N16[r as usize]), |o| shift16_imm(o, op, r, 8));
                c.add(format!("{name} {}, 1", N8[r as usize]), |o| shift8_imm(o, op, r, 1));
                c.add(format!("{name} {}, 5", N8[r as usize]), |o| shift8_imm(o, op, r, 5));
            }
        }
        c.add("shld r9, r10, 17".into(), |o| shld_imm(o, true, R9, R10, 17));
        c.add("shld r9, r10, cl".into(), |o| shld_cl(o, true, R9, R10));
        c.add("shrd eax, ebx, 5".into(), |o| shrd_imm(o, false, RAX, RBX, 5));
        c.add("shrd r12, r13, cl".into(), |o| shrd_cl(o, true, R12, R13));
        c.add("bsf r11, r12".into(), |o| bsf(o, true, R11, R12));
        c.add("bsr eax, ecx".into(), |o| bsr(o, false, RAX, RCX));
        c.add("popcnt r9, r15".into(), |o| popcnt(o, true, R9, R15));
        c.add("popcnt edx, edi".into(), |o| popcnt(o, false, RDX, RDI));

        // Atomics across all 4 widths + low/spl/high regs
        let am = Mem::base(R13, 0);
        for (w, ptr, regs) in [
            (Width::B8, "byte ptr", &N8[..]),
            (Width::B16, "word ptr", &N16[..]),
            (Width::B32, "dword ptr", &N32[..]),
            (Width::B64, "qword ptr", &N64[..]),
        ] {
            for r in [RAX, RSI, R10] {
                let rn = regs[r as usize];
                c.add(format!("xchg {ptr} [r13], {rn}"), |o| xchg_mr(o, w, am, r));
                c.add(format!("lock xadd {ptr} [r13], {rn}"), |o| lock_xadd_mr(o, w, am, r));
                c.add(format!("lock cmpxchg {ptr} [r13], {rn}"), |o| lock_cmpxchg_mr(o, w, am, r));
                for (op, name) in [(Alu::Add, "add"), (Alu::Sub, "sub"), (Alu::And, "and"), (Alu::Or, "or"), (Alu::Xor, "xor")] {
                    c.add(format!("lock {name} {ptr} [r13], {rn}"), |o| lock_alu_mr(o, op, w, am, r));
                }
            }
        }

        // SSE2 scalar FP, conversions, bitwise, SSE4.1 round
        for (op, name) in [
            (FpOp::Add, "add"), (FpOp::Sub, "sub"), (FpOp::Mul, "mul"),
            (FpOp::Div, "div"), (FpOp::Sqrt, "sqrt"), (FpOp::Min, "min"), (FpOp::Max, "max"),
        ] {
            c.add(format!("{name}sd xmm2, xmm14"), |o| fp_rr(o, op, false, XMM2, XMM14));
            c.add(format!("{name}ss xmm11, xmm3"), |o| fp_rr(o, op, true, XMM11, XMM3));
            c.add(format!("{name}sd xmm9, qword ptr [rsp + 8]"), |o| fp_rm(o, op, false, XMM9, m));
            c.add(format!("{name}ss xmm1, dword ptr [rsp + 8]"), |o| fp_rm(o, op, true, XMM1, m));
        }
        c.add("ucomisd xmm1, qword ptr [rsp + 8]".into(), |o| ucomisd_rm(o, XMM1, m));
        c.add("ucomiss xmm12, xmm4".into(), |o| ucomiss(o, XMM12, XMM4));
        c.add("ucomiss xmm0, dword ptr [rsp + 8]".into(), |o| ucomiss_rm(o, XMM0, m));
        c.add("movsd qword ptr [rsp + 8], xmm15".into(), |o| movsd_mr(o, m, XMM15));
        c.add("movss xmm10, xmm5".into(), |o| movss_rr(o, XMM10, XMM5));
        c.add("movss xmm10, dword ptr [rsp + 8]".into(), |o| movss_rm(o, XMM10, m));
        c.add("movss dword ptr [rsp + 8], xmm10".into(), |o| movss_mr(o, m, XMM10));
        c.add("movaps xmm9, xmm1".into(), |o| movaps_rr(o, XMM9, XMM1));
        c.add("movapd xmm1, xmm9".into(), |o| movapd_rr(o, XMM1, XMM9));
        c.add("movq xmm9, r12".into(), |o| mov_xg(o, true, XMM9, R12));
        c.add("movd xmm2, edi".into(), |o| mov_xg(o, false, XMM2, RDI));
        c.add("movq r12, xmm9".into(), |o| mov_gx(o, true, R12, XMM9));
        c.add("movd edi, xmm2".into(), |o| mov_gx(o, false, RDI, XMM2));
        c.add("cvtsi2sd xmm3, r14".into(), |o| cvtsi2fp(o, false, true, XMM3, R14));
        c.add("cvtsi2sd xmm3, eax".into(), |o| cvtsi2fp(o, false, false, XMM3, RAX));
        c.add("cvtsi2ss xmm12, r8".into(), |o| cvtsi2fp(o, true, true, XMM12, R8));
        c.add("cvttsd2si r13, xmm7".into(), |o| cvttfp2si(o, false, true, R13, XMM7));
        c.add("cvttss2si ecx, xmm11".into(), |o| cvttfp2si(o, true, false, RCX, XMM11));
        c.add("cvtsd2ss xmm1, xmm14".into(), |o| cvtsd2ss(o, XMM1, XMM14));
        c.add("cvtss2sd xmm14, xmm1".into(), |o| cvtss2sd(o, XMM14, XMM1));
        c.add("xorpd xmm8, xmm9".into(), |o| xorpd_rr(o, XMM8, XMM9));
        c.add("xorpd xmm8, xmmword ptr [rsp + 8]".into(), |o| xorpd_rm(o, XMM8, m));
        c.add("andpd xmm2, xmm14".into(), |o| andpd_rr(o, XMM2, XMM14));
        c.add("andpd xmm2, xmmword ptr [rsp + 8]".into(), |o| andpd_rm(o, XMM2, m));
        c.add("xorps xmm1, xmm12".into(), |o| xorps_rr(o, XMM1, XMM12));
        c.add("xorps xmm1, xmmword ptr [rsp + 8]".into(), |o| xorps_rm(o, XMM1, m));
        c.add("andps xmm12, xmm3".into(), |o| andps_rr(o, XMM12, XMM3));
        c.add("andps xmm12, xmmword ptr [rsp + 8]".into(), |o| andps_rm(o, XMM12, m));
        c.add("roundsd xmm2, xmm10, 9".into(), |o| roundfp(o, false, XMM2, XMM10, 9));
        c.add("roundss xmm11, xmm3, 11".into(), |o| roundfp(o, true, XMM11, XMM3, 11));

        // SSE2 128-bit vector / packet ops
        c.add("movdqu xmm14, xmmword ptr [rsp + 8]".into(), |o| movdqu_rm(o, XMM14, m));
        c.add("movdqa xmm2, xmm13".into(), |o| movdqa_rr(o, XMM2, XMM13));
        c.add("movdqa xmm2, xmmword ptr [rsp + 8]".into(), |o| movdqa_rm(o, XMM2, m));
        c.add("movdqa xmmword ptr [rsp + 8], xmm13".into(), |o| movdqa_mr(o, m, XMM13));
        c.add("pxor xmm0, xmm15".into(), |o| pxor(o, XMM0, XMM15));
        c.add("pand xmm1, xmm14".into(), |o| pand(o, XMM1, XMM14));
        c.add("pandn xmm14, xmm1".into(), |o| pandn(o, XMM14, XMM1));
        c.add("por xmm3, xmm11".into(), |o| por(o, XMM3, XMM11));
        c.add("paddb xmm1, xmm2".into(), |o| paddb(o, XMM1, XMM2));
        c.add("paddw xmm9, xmm2".into(), |o| paddw(o, XMM9, XMM2));
        c.add("paddd xmm1, xmm10".into(), |o| paddd(o, XMM1, XMM10));
        c.add("paddq xmm11, xmm12".into(), |o| paddq(o, XMM11, XMM12));
        c.add("psubb xmm1, xmm2".into(), |o| psubb(o, XMM1, XMM2));
        c.add("psubw xmm9, xmm2".into(), |o| psubw(o, XMM9, XMM2));
        c.add("psubd xmm1, xmm10".into(), |o| psubd(o, XMM1, XMM10));
        c.add("psubq xmm11, xmm12".into(), |o| psubq(o, XMM11, XMM12));
        c.add("psadbw xmm14, xmm15".into(), |o| psadbw(o, XMM14, XMM15));
        c.add("pmaddwd xmm14, xmm3".into(), |o| pmaddwd(o, XMM14, XMM3));
        c.add("pcmpeqb xmm1, xmm9".into(), |o| pcmpeqb(o, XMM1, XMM9));
        c.add("pcmpeqw xmm10, xmm2".into(), |o| pcmpeqw(o, XMM10, XMM2));
        c.add("pcmpeqd xmm11, xmm12".into(), |o| pcmpeqd(o, XMM11, XMM12));
        c.add("pcmpgtb xmm1, xmm9".into(), |o| pcmpgtb(o, XMM1, XMM9));
        c.add("pcmpgtw xmm10, xmm2".into(), |o| pcmpgtw(o, XMM10, XMM2));
        c.add("pcmpgtd xmm11, xmm12".into(), |o| pcmpgtd(o, XMM11, XMM12));
        c.add("pmovmskb r11d, xmm14".into(), |o| pmovmskb(o, R11, XMM14));
        c.add("pshufd xmm9, xmm3, 0x4e".into(), |o| pshufd(o, XMM9, XMM3, 0x4E));
        c.add("punpcklbw xmm1, xmm2".into(), |o| punpcklbw(o, XMM1, XMM2));
        c.add("punpckhbw xmm9, xmm2".into(), |o| punpckhbw(o, XMM9, XMM2));
        c.add("punpcklwd xmm1, xmm10".into(), |o| punpcklwd(o, XMM1, XMM10));
        c.add("punpckhwd xmm11, xmm12".into(), |o| punpckhwd(o, XMM11, XMM12));
        c.add("punpckldq xmm1, xmm2".into(), |o| punpckldq(o, XMM1, XMM2));
        c.add("punpckhdq xmm9, xmm2".into(), |o| punpckhdq(o, XMM9, XMM2));
        c.add("punpcklqdq xmm1, xmm10".into(), |o| punpcklqdq(o, XMM1, XMM10));
        c.add("punpckhqdq xmm11, xmm12".into(), |o| punpckhqdq(o, XMM11, XMM12));
        c.add("psrldq xmm14, 8".into(), |o| psrldq(o, XMM14, 8));
        c.add("pslldq xmm2, 4".into(), |o| pslldq(o, XMM2, 4));
        c.add("psrad xmm9, 31".into(), |o| psrad_imm(o, XMM9, 31));
        c.add("psrld xmm1, 16".into(), |o| psrld_imm(o, XMM1, 16));
        c.add("pslld xmm15, 3".into(), |o| pslld_imm(o, XMM15, 3));
        c.add("psrlq xmm14, 32".into(), |o| psrlq_imm(o, XMM14, 32));
        c.add("psllq xmm3, 1".into(), |o| psllq_imm(o, XMM3, 1));
        c.add("psrlw xmm14, 8".into(), |o| psrlw_imm(o, XMM14, 8));
        c.add("psllw xmm3, 4".into(), |o| psllw_imm(o, XMM3, 4));
        c.add("psraw xmm9, 15".into(), |o| psraw_imm(o, XMM9, 15));
        c.add("pmullw xmm12, xmm13".into(), |o| pmullw(o, XMM12, XMM13));
        c.add("pmuludq xmm7, xmm15".into(), |o| pmuludq(o, XMM7, XMM15));
        c.add("pminub xmm8, xmm9".into(), |o| pminub(o, XMM8, XMM9));
        c.add("pmaxub xmm10, xmm11".into(), |o| pmaxub(o, XMM10, XMM11));
        c.add("pminsw xmm1, xmm12".into(), |o| pminsw(o, XMM1, XMM12));
        c.add("pmaxsw xmm13, xmm2".into(), |o| pmaxsw(o, XMM13, XMM2));
        c.add("pshuflw xmm10, xmm7, 0".into(), |o| pshuflw(o, XMM10, XMM7, 0));
        c.add("shufps xmm12, xmm13, 0x88".into(), |o| shufps(o, XMM12, XMM13, 0x88));
        c.add("unpcklps xmm12, xmm3".into(), |o| unpcklps(o, XMM12, XMM3));
        c.add("unpcklpd xmm1, xmm13".into(), |o| unpcklpd(o, XMM1, XMM13));
        c.add("unpckhpd xmm9, xmm9".into(), |o| unpckhpd(o, XMM9, XMM9));
        c.add("movhpd xmm9, qword ptr [rbx + 8]".into(), |o| movhpd_rm(o, XMM9, Mem::base(RBX, 8)));
        c.add("sqrtpd xmm9, xmm2".into(), |o| fp_vec_rr(o, FpOp::Sqrt, false, XMM9, XMM2));
        c.add("addps xmm12, xmm13".into(), |o| fp_vec_rr(o, FpOp::Add, true, XMM12, XMM13));
        c.add("subps xmm1, xmm14".into(), |o| fp_vec_rr(o, FpOp::Sub, true, XMM1, XMM14));
        c.add("mulps xmm15, xmm2".into(), |o| fp_vec_rr(o, FpOp::Mul, true, XMM15, XMM2));
        c.add("divps xmm3, xmm7".into(), |o| fp_vec_rr(o, FpOp::Div, true, XMM3, XMM7));
        c.add("addpd xmm12, xmm13".into(), |o| fp_vec_rr(o, FpOp::Add, false, XMM12, XMM13));
        c.add("subpd xmm1, xmm14".into(), |o| fp_vec_rr(o, FpOp::Sub, false, XMM1, XMM14));
        c.add("mulpd xmm15, xmm2".into(), |o| fp_vec_rr(o, FpOp::Mul, false, XMM15, XMM2));
        c.add("divpd xmm3, xmm7".into(), |o| fp_vec_rr(o, FpOp::Div, false, XMM3, XMM7));

        c.verify();
    }

    #[test]
    fn matches_system_assembler_branches() {
        let mut ours = Vec::new();
        let mut asm = String::new();
        // Forward rel8 jumps (+4 bytes over 4 nops)
        for (cc, name) in CC {
            let at = jcc_rel8(&mut ours, cc, 0);
            for _ in 0..4 { nop(&mut ours); }
            let target = ours.len();
            patch_rel8(&mut ours, at, target);
            asm.push_str(&format!("j{name} 1f\nnop\nnop\nnop\nnop\n1:\n"));
        }
        // Forward jmp rel8 (+3 nops)
        let at = jmp_rel8(&mut ours, 0);
        for _ in 0..3 { nop(&mut ours); }
        let target = ours.len();
        patch_rel8(&mut ours, at, target);
        asm.push_str("jmp 1f\nnop\nnop\nnop\n1:\n");
        // Forward rel32 jumps (> 127 bytes over 140 nops, forcing 32-bit displacement)
        for (cc, name) in CC {
            let at = jcc_rel32(&mut ours, cc, 0);
            for _ in 0..140 { nop(&mut ours); }
            let target = ours.len();
            patch_rel32(&mut ours, at, target);
            asm.push_str(&format!("j{name} 1f\n.fill 140, 1, 0x90\n1:\n"));
        }
        // Forward jmp rel32 & call rel32 (> 127 bytes)
        let at = jmp_rel32(&mut ours, 0);
        for _ in 0..140 { nop(&mut ours); }
        let target = ours.len();
        patch_rel32(&mut ours, at, target);
        asm.push_str("jmp 1f\n.fill 140, 1, 0x90\n1:\n");
        let at = call_rel32(&mut ours, 0);
        for _ in 0..16 { nop(&mut ours); }
        let target = ours.len();
        patch_rel32(&mut ours, at, target);
        asm.push_str("call 1f\n.fill 16, 1, 0x90\n1:\n");

        if let Some(theirs) = assemble_x64(&asm) {
            assert_eq!(ours, theirs, "branch encoding mismatch");
        }
    }

    #[test]
    fn branch_patching_and_mov_imm_lengths() {
        // Golden check for rel32 / rel8 patching (always runs on every host, even ARM64 Linux).
        let mut buf = Vec::new();
        let j1 = jmp_rel32(&mut buf, 0);
        let j2 = jcc_rel32(&mut buf, Cc::NE, 0);
        let j3 = jcc_rel8(&mut buf, Cc::O, 0);
        let c1 = call_rel32(&mut buf, 0);
        let target = buf.len();
        nop(&mut buf);
        let back = jmp_rel8(&mut buf, 0);
        patch_rel32(&mut buf, j1, target);
        patch_rel32(&mut buf, j2, target);
        patch_rel8(&mut buf, j3, target);
        patch_rel32(&mut buf, c1, target);
        patch_rel8(&mut buf, back, 0);

        assert_eq!(i32::from_le_bytes(buf[j1..j1 + 4].try_into().unwrap()), (target - (j1 + 4)) as i32);
        assert_eq!(i32::from_le_bytes(buf[j2..j2 + 4].try_into().unwrap()), (target - (j2 + 4)) as i32);
        assert_eq!(buf[j3] as i8, (target - (j3 + 1)) as i8);
        assert_eq!(i32::from_le_bytes(buf[c1..c1 + 4].try_into().unwrap()), (target - (c1 + 4)) as i32);
        assert_eq!(buf[back] as i8, -(buf.len() as i8));

        // Verify mov_imm_len matches emitted byte count across all boundaries and registers.
        for r in [RAX, RSP, R8, R15] {
            for clobber in [false, true] {
                for v in [
                    0u64, 1, 0x7FFF_FFFF, 0x8000_0000, u32::MAX as u64,
                    (i32::MIN as i64) as u64, (-1i64) as u64,
                    0x1_0000_0000, (i32::MIN as i64 - 1) as u64, 0x0123_4567_89AB_CDEF,
                ] {
                    let mut out = Vec::new();
                    mov_imm(&mut out, r, v, clobber);
                    assert_eq!(out.len(), mov_imm_len(r, v, clobber), "r={r} v={v:#x} clobber={clobber}");
                }
            }
        }

        // Golden encodings for key tricky forms (REX spl, SIB rsp/r12, disp8 rbp/r13, RIP-rel).
        let mut g = Vec::new();
        setcc(&mut g, Cc::E, RSP); // sete spl -> 40 0f 94 c4
        assert_eq!(g, [0x40, 0x0F, 0x94, 0xC4]);
        g.clear();
        mov_rm(&mut g, true, R12, Mem::base(RSP, 0)); // mov r12, [rsp] -> 4c 8b 24 24
        assert_eq!(g, [0x4C, 0x8B, 0x24, 0x24]);
        g.clear();
        mov_rm(&mut g, true, RAX, Mem::base(RBP, 0)); // mov rax, [rbp] -> 48 8b 45 00
        assert_eq!(g, [0x48, 0x8B, 0x45, 0x00]);
        g.clear();
        mov_rm(&mut g, true, RAX, Mem::base(R13, 0)); // mov rax, [r13] -> 49 8b 45 00
        assert_eq!(g, [0x49, 0x8B, 0x45, 0x00]);
        g.clear();
        lea(&mut g, true, RDI, Mem::rip(0x1234)); // lea rdi, [rip + 0x1234] -> 48 8d 3d 34 12 00 00
        assert_eq!(g, [0x48, 0x8D, 0x3D, 0x34, 0x12, 0x00, 0x00]);

        // Every Cc inverts back to itself.
        for (cc, _) in CC {
            assert_eq!(cc.invert().invert(), cc);
            assert_ne!(cc.invert(), cc);
        }
    }
}
