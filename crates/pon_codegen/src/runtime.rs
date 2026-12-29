//! The routines of `pon_ir::Runtime`, written with the encoders of `enc`.
//! Their registers are documented in lib.rs.
use crate::enc::*;
use crate::{FORMAT_BOOL, FORMAT_DEBUG, FORMAT_FIXED, FORMAT_I32, FORMAT_UNSIGNED, TRAP_MESSAGES};
use pon_ir::*;

pub fn all() -> Vec<(Runtime, CompiledFn)> {
    vec![
        (Runtime::Start, start()),
        (Runtime::Panic, panic()),
        (Runtime::PanicBounds, panic_bounds()),
        (Runtime::PrintF64, print_f64()),
        (Runtime::PanicBytes, panic_bytes()),
        (Runtime::FormatF64, format()),
    ]
}

#[derive(Default)]
struct Asm(CompiledFn);
impl Asm {
    fn put(&mut self, words: &[u32]) { self.0.code.extend_from_slice(words) }
    fn here(&self) -> u32 { self.0.code.len() as u32 }
    fn call(&mut self, target: Target) {
        self.0.relocs.push(Reloc { at: self.here(), kind: RelocKind::Branch26, target });
        self.put(&[BL]);
    }
    fn import(&mut self, i: Import) { self.call(Target::Import(i)) }
    fn address(&mut self, reg: u32, target: Target) {
        let at = self.here();
        self.0.relocs.push(Reloc { at, kind: RelocKind::Page21, target });
        self.0.relocs.push(Reloc { at: at + 1, kind: RelocKind::PageOff12, target });
        self.put(&[adrp(reg), add_imm(true, reg, reg, 0)]);
    }
    fn text(&mut self, reg: u32, text: &str) {
        self.0.strs.push(text.as_bytes().to_vec());
        self.address(reg, Target::Str(self.0.strs.len() as u32 - 1));
    }
    /// A branch forward; `land` says where to.
    fn skip(&mut self, word: u32) -> u32 {
        self.put(&[word]);
        self.here() - 1
    }
    fn land(&mut self, from: u32) {
        let here = self.here();
        crate::patch(&mut self.0.code, from, here);
    }
    fn back(&mut self, word: u32, to: u32) {
        let at = self.skip(word);
        crate::patch(&mut self.0.code, at, to);
    }
}

fn start() -> CompiledFn {
    let mut a = Asm::default();
    a.put(&[stp_pre(FP, LR, SP, -16), add_imm(true, FP, SP, 0)]);
    // setvbuf(stdout, NULL, _IOLBF, 0)
    a.import(Import::Stdout);
    a.put(&[ldr_x(0, 0, 0), movz(true, 1, 0, 0), movz(false, 2, 1, 0), movz(true, 3, 0, 0)]);
    a.import(Import::Setvbuf);
    a.call(Target::Main);
    a.put(&[movz(false, 0, 0, 0), ldp_post(FP, LR, SP, 16), RET]);
    a.0
}

/// Room for four arguments of dprintf; the position goes to the first three.
fn panic_frame(a: &mut Asm) {
    a.put(&[stp_pre(FP, LR, SP, -16), add_imm(true, FP, SP, 0), sub_imm(true, SP, SP, 48)]);
    a.put(&[ldr_w(3, 3, 0), add_reg(false, 1, 1, 3)]);
    a.address(3, Target::FileName);
    a.put(&[str_x(3, SP, 0), str_x(1, SP, 1), str_x(2, SP, 2)]);
}

fn panic_exit(a: &mut Asm, format: &str) {
    a.text(1, format);
    a.put(&[movz(false, 0, 2, 0)]);
    a.import(Import::Dprintf);
    exit(a);
}

fn exit(a: &mut Asm) {
    a.put(&[movz(false, 0, 101, 0)]);
    a.import(Import::Exit);
    a.put(&[brk(1)]);
}

fn panic() -> CompiledFn {
    let mut a = Asm::default();
    panic_frame(&mut a);
    // x4 = message: x0 itself, or the text for a trap number.
    a.put(&[mov(4, 0)]);
    for (n, text) in TRAP_MESSAGES.iter().enumerate() {
        a.text(5, text);
        a.put(&[subs_imm(true, ZR, 0, n as u32), csel(true, 4, 5, 4, EQ)]);
    }
    a.put(&[str_x(4, SP, 3)]);
    panic_exit(&mut a, "panicked at %s:%u:%u:\n%s\n");
    a.0
}

fn panic_bounds() -> CompiledFn {
    let mut a = Asm::default();
    panic_frame(&mut a);
    a.put(&[str_x(4, SP, 3), str_x(0, SP, 4)]);
    panic_exit(&mut a, "panicked at %s:%u:%u:\nindex out of bounds: the len is %llu but the index is %llu\n");
    a.0
}

fn panic_bytes() -> CompiledFn {
    // Never returns, so these need no saving.
    const AT: u32 = 19;
    const LEN: u32 = 20;
    let mut a = Asm::default();
    panic_frame(&mut a);
    a.put(&[mov(AT, 4), mov(LEN, 5)]);
    a.text(1, "panicked at %s:%u:%u:\n");
    a.put(&[movz(false, 0, 2, 0)]);
    a.import(Import::Dprintf);
    // The message may contain NUL, and be longer than one write takes.
    let again = a.here();
    let done = a.skip(cbz(true, LEN));
    a.put(&[
        movz(true, 2, 0x4000, 1),
        shifted(SUBS, true, ZR, LEN, 2, LSL, 0),
        csel(true, 2, LEN, 2, LO),
        mov(1, AT),
        movz(false, 0, 2, 0),
    ]);
    a.import(Import::C(CFn::Write));
    a.put(&[subs_imm(true, ZR, 0, 0)]);
    let failed = a.skip(b_cond(LE));
    a.put(&[add_reg(true, AT, AT, 0), shifted(SUB, true, LEN, LEN, 0, LSL, 0)]);
    a.back(B, again);
    a.land(done);
    a.land(failed);
    a.text(1, "\n");
    a.put(&[movz(false, 0, 2, 0), movz(true, 2, 1, 0)]);
    a.import(Import::C(CFn::Write));
    exit(&mut a);
    a.0
}

fn print_f64() -> CompiledFn {
    let mut a = Asm::default();
    a.put(&[stp_pre(FP, LR, SP, -16), add_imm(true, FP, SP, 0), sub_imm(true, SP, SP, FORMAT_ROOM)]);
    a.put(&[add_imm(true, 0, SP, 0), movz(false, 2, crate::FORMAT_F64, 0)]);
    a.call(Target::Runtime(Runtime::FormatF64));
    // fwrite(sp, 1, length, stdout). The stub for stdout changes only x0.
    a.put(&[mov(2, 0)]);
    a.import(Import::Stdout);
    a.put(&[ldr_x(3, 0, 0), add_imm(true, 0, SP, 0), movz(true, 1, 1, 0)]);
    a.import(Import::Fwrite);
    a.put(&[add_imm(true, SP, SP, FORMAT_ROOM), ldp_post(FP, LR, SP, 16), RET]);
    a.0
}

const BYTE: Mem = Mem::int(0, false, true);
fn load_byte(t: u32, n: u32, off: i64) -> u32 { mem_imm(BYTE, t, n, off).unwrap() }
fn store(log2: u32, t: u32, n: u32, off: i64) -> u32 { mem_imm(Mem::int(log2, false, false), t, n, off).unwrap() }
/// Store the low byte of `t` at `n` and move `n` one further.
fn append(t: u32, n: u32) -> u32 { mem_post(Mem::int(0, false, false), t, n, 1) }
fn cmp(n: u32, imm: u32) -> u32 { subs_imm(true, ZR, n, imm) }
/// Up to eight characters as they lie in memory.
fn letters(a: &mut Asm, reg: u32, text: &str) {
    mov_imm(&mut a.0.code, reg, text.bytes().rev().fold(0, |v, c| v << 8 | c as u64));
}

/// `Runtime::FormatF64`: all of `Inst::Format` and `Inst::FormatFixed`.
/// Integers and whole decimals below 2^53 need no frame.
fn format() -> CompiledFn {
    let mut a = Asm::default();
    // x3 will say whether there is a minus sign. It is 0 here for FORMAT_UNSIGNED.
    a.put(&[subs_imm(false, 3, 2, FORMAT_UNSIGNED)]);
    let unsigned = a.skip(b_cond(EQ));
    let decimal = a.skip(b_cond(LO));
    a.put(&[subs_imm(false, ZR, 2, FORMAT_I32)]);
    let others = a.skip(b_cond(HI));
    let i64 = a.skip(b_cond(LO));
    a.put(&[sxtw(1, 1)]);
    a.land(i64);
    a.put(&[shift_imm(LSR, true, 3, 1, 63), cmp(1, 0), csneg(true, 1, 1, 1, GE)]);

    a.land(unsigned);
    let digits = a.here();
    write_digits(&mut a);

    a.land(others);
    a.put(&[subs_imm(false, ZR, 2, FORMAT_BOOL)]);
    let fixed = a.skip(b_cond(HI));
    letters(&mut a, 9, "false");
    letters(&mut a, 10, "true");
    a.put(&[
        cmp(1, 0),
        csel(true, 9, 10, 9, NE),
        store(3, 9, 0, 0),
        movz(true, 0, 5, 0),
        shifted(SUB, true, 0, 0, 1, LSL, 0),
        RET,
    ]);

    a.land(decimal);
    a.put(&[
        // Whole, and below 2^53?
        cvt_from_f(true, true, 1, 0, 0),
        cvt_to_f(true, true, 1, 1),
        fmov_xd(4, 0),
        shift_imm(LSR, true, 3, 4, 63),
        fcmp(0, 1),
    ]);
    let not_whole = a.skip(b_cond(NE));
    a.put(&[cmp(1, 0), csneg(true, 1, 1, 1, GE), shift_imm(LSR, true, 9, 1, 53)]);
    a.back(cbz(true, 9), digits);
    a.land(not_whole);
    let finite = unless_finite(&mut a);
    write_shortest(&mut a);

    a.land(finite);
    let special = a.here();
    // Moves leave the flags alone.
    letters(&mut a, 9, "NaN");
    a.put(&[fcmp(0, 0), movz(true, 5, 3, 0)]);
    let nan = a.skip(b_cond(VS));
    letters(&mut a, 9, "inf");
    a.put(&[cmp(4, 0)]);
    let plus = a.skip(b_cond(GE));
    letters(&mut a, 9, "-inf");
    a.put(&[movz(true, 5, 4, 0)]);
    a.land(nan);
    a.land(plus);
    a.put(&[store(2, 9, 0, 0), mov(0, 5), RET]);

    a.land(fixed);
    a.put(&[fmov_xd(4, 0)]);
    let finite = unless_finite(&mut a);
    a.put(&[
        stp_pre(FP, LR, SP, -16),
        add_imm(true, FP, SP, 0),
        sub_imm(true, SP, SP, 16),
        sub_imm(false, 2, 2, FORMAT_FIXED),
        str_x(2, SP, 0),
        mem_imm(Mem::float(3, false), 0, SP, 8).unwrap(),
        add_imm(true, 1, 2, FORMAT_ROOM),
    ]);
    a.text(2, "%.*f");
    a.import(Import::Snprintf);
    a.put(&[mov_w(0, 0), add_imm(true, SP, SP, 16), ldp_post(FP, LR, SP, 16), RET]);
    a.land(finite);
    a.back(B, special);
    a.0
}

/// Goes on if the decimal with the bits x4 is finite. Returns the branch to
/// what happens otherwise.
fn unless_finite(a: &mut Asm) -> u32 {
    a.put(&[shift_imm(LSL, true, 9, 4, 1), shift_imm(LSR, true, 9, 9, 53), cmp(9, 0x7FF)]);
    a.skip(b_cond(EQ))
}

/// Writes the integer x1, with a minus sign if x3 is 1 and ".0" at the end for
/// FORMAT_DEBUG, and returns. The digits are written from the last on, two at
/// a time, further on in the buffer, and then moved to its start.
fn write_digits(a: &mut Asm) {
    const FAR: u32 = 64;
    a.put(&[add_imm(true, 9, 0, FAR)]);
    // n / 100 is the upper half of n / 4 times this, divided by 4.
    mov_imm(&mut a.0.code, 10, 0x28F5_C28F_5C28_F5C3);
    a.put(&[movz(false, 11, 100, 0), movz(false, 12, 10, 0), movz(false, 13, 103, 0)]);
    let again = a.here();
    a.put(&[
        shift_imm(LSR, true, 14, 1, 2),
        umulh(14, 14, 10),
        shift_imm(LSR, true, 14, 14, 2),
        msub(true, 1, 14, 11, 1),
        // Below 100, n / 10 is n * 103 / 1024.
        madd(false, 15, 1, 13, ZR),
        shift_imm(LSR, false, 15, 15, 10),
        msub(false, 1, 15, 12, 1),
        shifted(ORR, false, 1, 15, 1, LSL, 8),
        logic_imm(ORR, false, 1, 1, bitmask(0x3030_3030, false).unwrap()),
        sub_imm(true, 9, 9, 2),
        store(1, 1, 9, 0),
        mov(1, 14),
    ]);
    a.back(cbnz(true, 14), again);
    a.put(&[
        // One zero too many?
        load_byte(1, 9, 0),
        cmp(1, b'0' as u32),
        add_imm(true, 14, 9, 1),
        csel(true, 9, 14, 9, EQ),
    ]);
    let positive = a.skip(cbz(true, 3));
    a.put(&[sub_imm(true, 9, 9, 1), movz(false, 1, b'-' as u32, 0), store(0, 1, 9, 0)]);
    a.land(positive);
    a.put(&[add_imm(true, 14, 0, FAR), subs_imm(false, ZR, 2, FORMAT_DEBUG)]);
    let plain = a.skip(b_cond(NE));
    letters(a, 1, ".0");
    a.put(&[store(1, 1, 14, 0), add_imm(true, 14, 14, 2)]);
    a.land(plain);
    a.put(&[
        mem_imm(Mem::float(4, true), 0, 9, 0).unwrap(),
        ldr_x(1, 9, 2),
        mem_imm(Mem::float(4, false), 0, 0, 0).unwrap(),
        str_x(1, 0, 2),
        shifted(SUB, true, 0, 14, 9, LSL, 0),
        RET,
    ]);
}

/// Writes the shortest decimal that reads back as d0, whose bits are x4, and,
/// of those, the one closest to it, which is what Rust's `{}` does. Returns.
///
/// Printf gives the closest decimal of some number of digits, and strtod tells
/// whether it reads back. A decimal of up to 15 digits survives the way
/// through an f64 of full precision, so if a short one exists, the closest of
/// 15 digits is that one with zeros after it. Otherwise 16 digits are tried,
/// and 17 always do. Numbers below 2^-1022 have less precision, so there every
/// length is tried.
///
/// If any decimal of 16 digits reads back then so does the closest one, except
/// at powers of two: numbers below are twice as dense as above, so the closest
/// may be below and fail while the next one up is further away and works.
///
/// Two decimals of 16 or 17 digits can be equally close. Then printf takes the
/// even one and Rust the upper one. Such a number is exactly half a unit from
/// both, which more digits show: a 5 and then only zeros. (With 15 digits or
/// fewer, half a unit is too far to read back.)
fn write_shortest(a: &mut Asm) {
    /// Saved registers.
    const SAVED: i32 = 64;
    /// Offsets from sp: 16 bytes of printf arguments, what printf wrote (at
    /// most 24 bytes), and the same with more digits (at most 68 bytes).
    const TEXT: u32 = 16;
    const LONG: u32 = 48;
    const FRAME: u32 = 128;
    /// Enough to tell a tie from the nearest miss: an f64 that is not halfway
    /// between two decimals of 17 digits differs from that by over 1e-40 of it.
    const MANY_DIGITS: u32 = 60;
    /// Digits after the first.
    const MORE: u32 = 19;
    const BITS: u32 = 20;
    const BUF: u32 = 21;
    /// 1 for `{:?}`, 0 for `{}`.
    const DEBUG: u32 = 22;
    /// The absolute value.
    const D8: u32 = 8;

    a.put(&[
        stp_pre(FP, LR, SP, -SAVED),
        add_imm(true, FP, SP, 0),
        stp(MORE, BITS, SP, 16),
        stp(BUF, DEBUG, SP, 32),
        stp_d(8, 9, SP, 48),
        sub_imm(true, SP, SP, FRAME),
        fp2(FABS, D8, 0),
        mov(BITS, 4),
        mov(BUF, 0),
        mov_w(DEBUG, 2),
        movz(true, 10, 14, 0),
        // x9 = exponent field
        cmp(9, 0),
        csel(true, MORE, ZR, 10, EQ),
    ]);
    let print = |a: &mut Asm, more: u32, to: u32, size: u32| {
        a.put(&[
            str_x(more, SP, 0),
            mem_imm(Mem::float(3, false), D8, SP, 8).unwrap(),
            add_imm(true, 0, SP, to),
            movz(true, 1, size, 0),
        ]);
        a.text(2, "%.*e");
        a.import(Import::Snprintf);
    };
    let again = a.here();
    print(a, MORE, TEXT, LONG - TEXT);
    let read_back = |a: &mut Asm| {
        a.put(&[add_imm(true, 0, SP, TEXT), movz(true, 1, 0, 0)]);
        a.import(Import::Strtod);
        a.put(&[fcmp(0, D8)]);
        a.skip(b_cond(EQ))
    };
    let good = read_back(a);
    // 16 digits of a power of two: try the next decimal up. The tests show
    // that the last digit is never 9 where that helps.
    a.put(&[cmp(MORE, 15)]);
    let other_length = a.skip(b_cond(NE));
    a.put(&[shift_imm(LSL, true, 9, BITS, 12)]);
    let no_power = a.skip(cbnz(true, 9));
    // In the text, digit k is at offset k from the second one on.
    let last = (TEXT + 16) as i64;
    a.put(&[load_byte(9, SP, last), add_imm(false, 9, 9, 1), store(0, 9, SP, last)]);
    let done = read_back(a);
    a.land(other_length);
    a.land(no_power);
    a.put(&[add_imm(true, MORE, MORE, 1)]);
    a.back(B, again);

    a.land(good);
    a.put(&[cmp(MORE, 15)]);
    let no_tie = a.skip(b_cond(LT));
    a.put(&[movz(true, 9, MANY_DIGITS, 0)]);
    print(a, 9, LONG, FRAME - LONG);
    // Rounded down, that is, are the digits up to the last (x11 and x12) the same?
    a.put(&[
        add_imm(true, 11, SP, TEXT + 1),
        add_reg(true, 11, 11, MORE),
        add_imm(true, 12, 11, LONG - TEXT),
        load_byte(9, 11, 0),
        load_byte(10, 12, 0),
        shifted(SUBS, true, ZR, 9, 10, LSL, 0),
    ]);
    let no_tie2 = a.skip(b_cond(NE));
    a.put(&[load_byte(10, 12, 1), cmp(10, b'5' as u32)]);
    let no_tie3 = a.skip(b_cond(NE));
    let zeros = a.here();
    a.put(&[load_byte(10, 12, 2), add_imm(true, 12, 12, 1), cmp(10, b'0' as u32)]);
    a.back(b_cond(EQ), zeros);
    a.put(&[cmp(10, b'e' as u32)]);
    let no_tie4 = a.skip(b_cond(NE));
    // The digit is even, so adding 1 needs no carry.
    a.put(&[add_imm(false, 9, 9, 1), store(0, 9, 11, 0)]);

    // The text is D.DDDe-XX, or De-XX if MORE is 0.
    for at in [done, no_tie, no_tie2, no_tie3, no_tie4] {
        a.land(at);
    }
    a.put(&[
        // x0 = the digits in a row: the first one takes the place of the point.
        add_imm(true, 9, SP, TEXT),
        load_byte(10, 9, 0),
        add_imm(true, 0, 9, 1),
        store(0, 10, 0, 0),
        cmp(MORE, 0),
        csel(true, 0, 9, 0, EQ),
        // x11 = the last digit, x14 = the sign of the exponent, x2 = the exponent
        add_reg(true, 11, 0, MORE),
        add_imm(true, 14, 11, 2),
        add_imm(true, 12, 11, 3),
        movz(true, 2, 0, 0),
        movz(true, 13, 10, 0),
    ]);
    let exponent = a.here();
    a.put(&[load_byte(10, 12, 0), add_imm(true, 12, 12, 1)]);
    let parsed = a.skip(cbz(false, 10));
    a.put(&[sub_imm(true, 10, 10, b'0' as u32), madd(true, 2, 2, 13, 10)]);
    a.back(B, exponent);
    a.land(parsed);
    a.put(&[load_byte(15, 14, 0), cmp(15, b'-' as u32), csneg(true, 2, 2, 2, NE)]);
    // Drop zeros at the end; the first digit is not zero.
    let zeros = a.here();
    a.put(&[load_byte(10, 11, 0), sub_imm(true, 11, 11, 1), cmp(10, b'0' as u32)]);
    a.back(b_cond(EQ), zeros);
    a.put(&[
        // x1 = number of digits, x3 = where to write
        shifted(SUB, true, 1, 11, 0, LSL, 0),
        add_imm(true, 1, 1, 2),
        mov(3, BUF),
        cmp(BITS, 0),
    ]);
    let positive = a.skip(b_cond(GE));
    a.put(&[movz(false, 10, b'-' as u32, 0), append(10, 3)]);
    a.land(positive);

    // `{:?}` has an exponent unless it is from -4 to 15.
    let plain = a.skip(cbz(true, DEBUG));
    a.put(&[add_imm(true, 9, 2, 4), cmp(9, 20)]);
    let plain2 = a.skip(b_cond(LO));
    a.put(&[load_byte(10, 0, 0), append(10, 3), movz(true, 4, 1, 0), cmp(1, 1)]);
    let one_digit = a.skip(b_cond(EQ));
    a.put(&[movz(false, 10, b'.' as u32, 0), append(10, 3)]);
    let digit = a.here();
    a.put(&[
        mem_reg(BYTE, 10, 0, 4, false),
        append(10, 3),
        add_imm(true, 4, 4, 1),
        shifted(SUBS, true, ZR, 4, 1, LSL, 0),
    ]);
    a.back(b_cond(LO), digit);
    a.land(one_digit);
    a.put(&[movz(false, 10, b'e' as u32, 0), append(10, 3), cmp(15, b'-' as u32)]);
    let no_minus = a.skip(b_cond(NE));
    a.put(&[append(15, 3)]);
    a.land(no_minus);
    // The exponent has a zero in front if it is below 10.
    a.put(&[load_byte(10, 14, 1), cmp(10, b'0' as u32), add_imm(true, 9, 14, 1), csel(true, 14, 9, 14, EQ)]);
    let digit = a.here();
    a.put(&[add_imm(true, 14, 14, 1), load_byte(10, 14, 0)]);
    let end = a.skip(cbz(false, 10));
    a.put(&[append(10, 3)]);
    a.back(B, digit);

    a.land(plain);
    a.land(plain2);
    a.put(&[
        // x4 runs over the decimal places, 0 being the first digit's, from
        // min(exponent, 0) to x5 = max(exponent + 1, digits), or
        // max(exponent + 2, digits) for `{:?}`.
        cmp(2, 0),
        csel(true, 4, 2, ZR, LT),
        add_imm(true, 5, 2, 1),
        add_reg(true, 5, 5, DEBUG),
        shifted(SUBS, true, ZR, 5, 1, LSL, 0),
        csel(true, 5, 5, 1, GT),
    ]);
    let place = a.here();
    a.put(&[movz(false, 10, b'0' as u32, 0), shifted(SUBS, true, ZR, 4, 1, LSL, 0)]);
    let outside = a.skip(b_cond(HS));
    a.put(&[mem_reg(BYTE, 10, 0, 4, false)]);
    a.land(outside);
    a.put(&[
        append(10, 3),
        // The point follows the place of the ones, if anything does.
        shifted(SUBS, true, ZR, 4, 2, LSL, 0),
        add_imm(true, 4, 4, 1),
    ]);
    let not_ones = a.skip(b_cond(NE));
    a.put(&[shifted(SUBS, true, ZR, 4, 5, LSL, 0)]);
    let nothing = a.skip(b_cond(EQ));
    a.put(&[movz(false, 10, b'.' as u32, 0), append(10, 3)]);
    a.land(not_ones);
    a.land(nothing);
    a.put(&[shifted(SUBS, true, ZR, 4, 5, LSL, 0)]);
    a.back(b_cond(LT), place);

    a.land(end);
    a.put(&[
        shifted(SUB, true, 0, 3, BUF, LSL, 0),
        add_imm(true, SP, SP, FRAME),
        ldp_d(8, 9, SP, 48),
        ldp(BUF, DEBUG, SP, 32),
        ldp(MORE, BITS, SP, 16),
        ldp_post(FP, LR, SP, SAVED),
        RET,
    ]);
}
