//! What Windows has instead of the C library of Unix, for ARM64: `x64/win.rs` once more, with the same state.
//!
//! Tovi's own code is that of Linux ARM64 there. For functions with a fixed number of parameters Windows keeps to
//! the rules of ARM as Linux does, so most of an `Import` is a jump through the table of addresses (`thunk`). The
//! others are written here. They differ from Linux in three things:
//! * A function of Windows with `...` takes decimals in x registers. None is called: `print` puts the arguments
//!   in a row and gives `__stdio_common_vsprintf` their address.
//! * x18 belongs to the system. Nothing here names it.
//! * A function of Windows that needs less than a page of stack touches it anywhere, so the word at sp must have been
//!   touched when it is called, or the page that lets the stack grow could be skipped. Tovi's frames may leave up
//!   to 1 KiB below their last touched word. So every function here touches the word at sp before it calls Windows.
//!
//! Every function with a frame begins with `stp x29, x30, [sp, -n]!` and `mov x29, sp`, from which the linker makes
//! what the system needs to walk the stack (`pe::frames_arm64`).
use crate::enc::*;
use crate::runtime::Asm;
use crate::x64::win::{
    same, ARGV, AT, BEGIN, BROKEN_PIPE, BUFFER, CODE, END, FAILED, FIRST, HALF, IN, INPUT, INPUT_ROOM, INVALID_HANDLE, MESSAGE,
    MESSAGE_ROOM, NEXT, NO_UNICODE, OPERATION_ABORTED, OUT, PARTS, READ_ROOM, ROOM, STANDARD, STDIN, STDOUT, STOP, UTF8, WIDE, WIDE_ROOM,
};
use tovi_ir::*;

fn ucrt(name: &'static str) -> WinFn { WinFn { dll: Dll::Ucrt, name } }
fn kernel(name: &'static str) -> WinFn { WinFn { dll: Dll::Kernel32, name } }

const X: Mem = Mem::int(3, false, true);
const W: Mem = Mem::int(2, false, true);
const H: Mem = Mem::int(1, false, true);
const B8: Mem = Mem::int(0, false, true);
/// xt or wt = what is at xn + off, of 8, 4, 2 or 1 bytes.
fn load(m: Mem, t: u32, n: u32, off: i32) -> u32 { mem_imm(m, t, n, off as i64).expect("an offset with a form") }
fn store(m: Mem, t: u32, n: u32, off: i32) -> u32 { mem_imm(Mem::int(m.log2, false, false), t, n, off as i64).expect("an offset with a form") }
fn cmp(x: bool, n: u32, imm: i32) -> u32 { subs_imm(x, ZR, n, arith_imm(imm as u64).expect("a number with a form")) }
fn cmp_reg(x: bool, n: u32, m: u32) -> u32 { shifted(SUBS, x, ZR, n, m, LSL, 0) }
fn sub_reg(x: bool, d: u32, n: u32, m: u32) -> u32 { shifted(SUB, x, d, n, m, LSL, 0) }
fn number(a: &mut Asm, d: u32, v: u64) { mov_imm(a.0.code.arm64_mut(), d, v) }
/// xd = -1
fn minus_one(d: u32) -> u32 { movn(true, d, 0, 0) }

/// xd = xn + v, where n may be sp.
fn add(a: &mut Asm, d: u32, n: u32, v: i32) {
    let v = v as u32;
    assert!(v < 1 << 24);
    if v >> 12 != 0 { a.put(&[add_imm(true, d, n, v >> 12 | 1 << 12)]) }
    if v & 0xFFF != 0 || v >> 12 == 0 { a.put(&[add_imm(true, d, if v >> 12 != 0 { d } else { n }, v & 0xFFF)]) }
}

/// Calls `f` of Windows. Overwrites x16 and what a call may.
fn call(a: &mut Asm, f: WinFn) {
    a.address(16, Target::Win(f));
    a.put(&[ldr_x(16, 16, 0), BLR | 16 << 5]);
}

/// A frame: x29 and x30, then `saved` registers from x19 on, and below them `locals` bytes, which begin at sp.
#[derive(Clone, Copy)]
struct Frame { saved: u32, locals: u32 }
impl Frame {
    fn size(self) -> i32 { 16 + 8 * self.saved.next_multiple_of(2) as i32 }
    fn enter(saved: u32, locals: u32) -> (Asm, Frame) {
        let (mut a, f) = (Asm::default(), Frame { saved, locals: locals.next_multiple_of(16) });
        // This touches the word at the new sp.
        a.put(&[stp_pre(FP, LR, SP, -f.size()), add_imm(true, FP, SP, 0)]);
        for k in 0..saved.div_ceil(2) { a.put(&[stp(19 + 2 * k, 20 + 2 * k, SP, 16 + 16 * k as i32)]) }
        if f.locals != 0 {
            assert!(f.locals + f.size() as u32 <= 3072, "the caller may have left 1 KiB untouched");
            a.put(&[sub_imm(true, SP, SP, arith_imm(f.locals as u64).expect("a number with a form")), str_x(ZR, SP, 0)]);
        }
        (a, f)
    }
    fn leave(self, a: &mut Asm) {
        if self.locals != 0 { a.put(&[add_imm(true, SP, FP, 0)]) }
        for k in 0..self.saved.div_ceil(2) { a.put(&[ldp(19 + 2 * k, 20 + 2 * k, SP, 16 + 16 * k as i32)]) }
        a.put(&[ldp_post(FP, LR, SP, self.size()), RET]);
    }
}

/// Everything that programs can call, in the order of `Import::ALL`.
pub fn shims() -> Vec<(Import, CompiledFn)> {
    Import::ALL.into_iter().filter_map(|i| Some((i, shim(i)?))).collect()
}

fn shim(i: Import) -> Option<CompiledFn> {
    if let Some((name, _)) = same(i) { return Some(thunk(ucrt(name))) }
    if let Import::C(c) = i && let Some((dll, name, n)) = c.windows() { return Some(if n > 6 { spread(WinFn { dll, name }, n) } else { thunk(WinFn { dll, name }) }) }
    Some(match i {
        Import::Printf => print(false),
        Import::Dprintf => print(true),
        Import::Snprintf => snprintf(),
        Import::Exit | Import::C(CFn::Exit) => exit(),
        // Who asks for a buffer has one already.
        Import::Setvbuf => zero(),
        Import::C(c) => match c {
            CFn::Argv => state(ARGV),
            CFn::Stdin => state(STDIN),
            CFn::Stdout => state(STDOUT),
            CFn::Fwrite => fwrite(),
            CFn::Flush => flush(),
            CFn::Ferror => ferror(),
            CFn::Errno => errno(),
            CFn::Strerror => strerror(),
            CFn::Write => write(),
            CFn::Fgetc => fgetc(),
            CFn::Ungetc => ungetc(),
            CFn::PosixGetline => getline(),
            CFn::ClockGetTime => clock_gettime(),
            CFn::Mmap => mmap(),
            CFn::Abort => abort(),
            _ => return None,
        },
        _ => return None,
    })
}

/// Goes on in `f`, which finds its arguments where ours are, and comes back to our caller. Without a frame.
fn thunk(f: WinFn) -> CompiledFn {
    let mut a = Asm::default();
    // The lowest word of the caller.
    a.put(&[ldr_x(ZR, SP, 0)]);
    a.address(16, Target::Win(f));
    a.put(&[ldr_x(16, 16, 0), br(16)]);
    a.0
}

/// Calls `f` with the `n` arguments that stand in the array at x0.
fn spread(f: WinFn, n: usize) -> CompiledFn {
    let (mut a, frame) = Frame::enter(0, 8 * n.saturating_sub(8) as u32);
    a.put(&[mov(9, 0)]);
    for k in 8..n { a.put(&[ldr_x(10, 9, k as u32), str_x(10, SP, k as u32 - 8)]) }
    for k in 0..n.min(8) { a.put(&[ldr_x(k as u32, 9, k as u32)]) }
    call(&mut a, f);
    frame.leave(&mut a);
    a.0
}

fn zero() -> CompiledFn {
    let mut a = Asm::default();
    a.put(&[movz(false, 0, 0, 0), RET]);
    a.0
}

/// The address of a variable. Changes only x0.
fn state(offset: i32) -> CompiledFn {
    let mut a = Asm::default();
    a.address(0, Target::Argv);
    if offset != 0 { add(&mut a, 0, 0, offset) }
    a.put(&[RET]);
    a.0
}

/// The handle of a standard stream: x0 = GetStdHandle(w0). The jump is taken where the program has none.
fn standard(a: &mut Asm) -> u32 {
    call(a, kernel("GetStdHandle"));
    a.put(&[add_imm(true, 9, 0, 1), cmp(true, 9, 1)]); // 0 or -1
    a.skip(b_cond(LS))
}

/// Does w9, the first byte of a character, ask for more than w10 bytes? Then the second jump is taken, and the first
/// one if no character of several bytes begins like this. Changes w11.
fn more(a: &mut Asm) -> (u32, u32) {
    a.put(&[sub_imm(false, 11, 9, 0xC2), cmp(false, 11, 0xF4 - 0xC2)]);
    let one = a.skip(b_cond(HI));
    a.put(&[movz(false, 11, 2, 0), cmp(false, 9, 0xE0)]);
    let two = a.skip(b_cond(LO));
    a.put(&[movz(false, 11, 3, 0), cmp(false, 9, 0xF0)]);
    let three = a.skip(b_cond(LO));
    a.put(&[movz(false, 11, 4, 0)]);
    a.land(two);
    a.land(three);
    a.put(&[cmp_reg(false, 10, 11)]);
    (one, a.skip(b_cond(LO)))
}

/// write(w0: 1, 2 or a handle, x1, x2) that goes on until all is written: `x2`, or -1 with `errno`. A console gets UTF-16.
/// No handle is 1 or 2. `tovi test` gives one to the program for the messages of panics.
/// As in Rust, everything goes well where there is no such stream, and a console takes nothing but UTF-8, whose
/// characters may come in parts.
fn write() -> CompiledFn {
    const DONE: i32 = 0;
    /// How many units of the text the console has not taken yet, and where they are.
    const WAITING: i32 = 4;
    const PART: i32 = 8;
    const AT: i32 = 16;
    const TEXT: i32 = 24;
    const UNITS: i32 = 1024;
    const FROM: u32 = 19;
    const LEFT: u32 = 20;
    const HANDLE: u32 = 21;
    const RESULT: u32 = 22;
    const CONSOLE: u32 = 23;
    const PENDING: u32 = 24;
    // w0 = MultiByteToWideChar(UTF8, MB_ERR_INVALID_CHARS, x2, w3, sp + TEXT, UNITS)
    let to_wide = |a: &mut Asm| {
        a.put(&[movz(false, 0, UTF8 as u32, 0), movz(false, 1, 8, 0)]);
        add(a, 4, SP, TEXT);
        a.put(&[movz(false, 5, UNITS as u32, 0)]);
        call(a, kernel("MultiByteToWideChar"));
    };
    let (mut a, frame) = Frame::enter(6, (TEXT + 2 * UNITS) as u32);
    a.put(&[mov(FROM, 1), mov(LEFT, 2), mov(RESULT, 2)]);
    // The upper half of w0 may hold anything.
    a.put(&[mov_w(8, 0)]);
    a.address(9, Target::Argv);
    a.put(&[add_ext(PENDING, 9, 8, 3)]);
    add(&mut a, PENDING, PENDING, PARTS - 8);
    a.put(&[cmp(false, 8, 2)]);
    let handle = a.skip(b_cond(HI));
    a.put(&[movn(false, 9, 9, 0), sub_reg(false, 0, 9, 0)]); // -10 - w0
    let absent = standard(&mut a);
    a.put(&[mov(8, 0)]);
    a.land(handle);
    a.put(&[mov(HANDLE, 8), mov(0, 8)]);
    add(&mut a, 1, SP, DONE);
    call(&mut a, kernel("GetConsoleMode"));
    a.put(&[mov_w(CONSOLE, 0)]);
    let again = a.here();
    let done = a.skip(cbz(true, LEFT));
    let console = a.skip(cbnz(false, CONSOLE));
    a.put(&[movz(false, 2, 0x4000, 1), cmp_reg(true, LEFT, 2), csel(true, 2, LEFT, 2, LO), mov(0, HANDLE), mov(1, FROM)]);
    add(&mut a, 3, SP, DONE);
    a.put(&[movz(true, 4, 0, 0)]);
    call(&mut a, kernel("WriteFile"));
    let failed = a.skip(cbz(false, 0));
    a.put(&[load(W, 9, SP, DONE)]);
    // w9 bytes went out.
    let next = a.here();
    let nothing = a.skip(cbz(false, 9));
    a.put(&[add_reg(true, FROM, FROM, 9), sub_reg(true, LEFT, LEFT, 9)]);
    a.back(B, again);

    a.land(console);
    a.put(&[load(W, 10, PENDING, 4)]);
    let none = a.skip(cbz(false, 10));
    // One more byte for the character that is not whole.
    a.put(&[load(B8, 9, FROM, 0), mem_reg(Mem::int(0, false, false), 9, PENDING, 10, false), add_imm(false, 10, 10, 1), store(W, 10, PENDING, 4),
        logic_imm(AND, false, 11, 9, bitmask(0xC0, false).unwrap()), cmp(false, 11, 0x80)]);
    let other = a.skip(b_cond(NE));
    a.put(&[add_imm(true, FROM, FROM, 1), sub_imm(true, LEFT, LEFT, 1), load(B8, 9, PENDING, 0)]);
    let (never, less) = more(&mut a);
    a.land(never);
    a.land(other);
    a.put(&[store(W, ZR, PENDING, 4), store(X, ZR, SP, PART), mov(2, PENDING), mov_w(3, 10)]);
    to_wide(&mut a);
    let failed3 = a.skip(cbz(false, 0));
    let put = a.skip(B);
    a.land(less);
    a.back(B, again);

    a.land(none);
    a.put(&[mov(10, LEFT), cmp(true, 10, UNITS)]);
    let all = a.skip(b_cond(LS));
    // No character is cut: the next part does not begin with 0b10xxxxxx.
    a.put(&[movz(false, 10, UNITS as u32 + 1, 0)]);
    let back = a.here();
    a.put(&[sub_imm(true, 10, 10, 1), cmp(true, 10, UNITS - 4)]);
    let odd = a.skip(b_cond(EQ));
    a.put(&[mem_reg(B8, 9, FROM, 10, false), logic_imm(AND, false, 9, 9, bitmask(0xC0, false).unwrap()), cmp(false, 9, 0x80)]);
    a.back(b_cond(EQ), back);
    a.land(odd);
    a.land(all);
    let shorter = a.here();
    a.put(&[store(X, 10, SP, PART), mov(2, FROM), mov_w(3, 10)]);
    to_wide(&mut a);
    let good = a.skip(cbnz(false, 0));
    // What is right before the fault goes out.
    a.put(&[load(X, 10, SP, PART), subs_imm(true, 10, 10, 1)]);
    a.back(b_cond(NE), shorter);
    // Up to three bytes of a character that goes on with the next output are kept.
    a.put(&[mov(10, LEFT), cmp(true, 10, 3)]);
    let failed2 = a.skip(b_cond(HI));
    a.put(&[load(B8, 9, FROM, 0)]);
    let (failed4, begun) = more(&mut a);
    let failed5 = a.skip(B);
    a.land(begun);
    a.put(&[store(W, 10, PENDING, 4)]);
    let keep = a.here();
    a.put(&[subs_imm(true, 10, 10, 1)]);
    let kept = a.skip(b_cond(MI));
    a.put(&[mem_reg(B8, 9, FROM, 10, false), mem_reg(Mem::int(0, false, false), 9, PENDING, 10, false)]);
    a.back(cbz(true, 10), keep);
    // The others begin with the bits 10.
    a.put(&[logic_imm(AND, false, 9, 9, bitmask(0xC0, false).unwrap()), cmp(false, 9, 0x80)]);
    a.back(b_cond(EQ), keep);
    a.put(&[store(W, ZR, PENDING, 4)]);
    let failed7 = a.skip(B);

    a.land(good);
    a.land(put);
    add(&mut a, 9, SP, TEXT);
    a.put(&[store(W, 0, SP, WAITING), store(X, 9, SP, AT)]);
    // A console may take a part of the text and say that all went well. Then the rest is given to it again.
    let rest = a.here();
    a.put(&[store(W, ZR, SP, DONE), mov(0, HANDLE), load(X, 1, SP, AT), load(W, 2, SP, WAITING)]);
    add(&mut a, 3, SP, DONE);
    a.put(&[movz(true, 4, 0, 0)]);
    call(&mut a, kernel("WriteConsoleW"));
    let failed6 = a.skip(cbz(false, 0));
    a.put(&[load(W, 9, SP, DONE), load(W, 10, SP, WAITING)]);
    let nothing2 = a.skip(cbz(false, 9));
    a.put(&[cmp_reg(false, 9, 10)]);
    let all = a.skip(b_cond(HS));
    a.put(&[sub_reg(false, 10, 10, 9), store(W, 10, SP, WAITING), load(X, 11, SP, AT), add_ext(11, 11, 9, 1), store(X, 11, SP, AT)]);
    a.back(B, rest);
    a.land(all);
    a.put(&[load(W, 9, SP, PART)]);
    a.back(cbz(false, 9), again);
    a.back(B, next);

    for at in [failed2, failed3, failed4, failed5, failed7] { a.land(at); }
    a.put(&[movz(false, 0, NO_UNICODE as u32, 0)]);
    call(&mut a, kernel("SetLastError"));
    a.land(failed);
    a.land(failed6);
    call(&mut a, kernel("GetLastError"));
    a.put(&[cmp(false, 0, INVALID_HANDLE)]);
    let absent2 = a.skip(b_cond(EQ));
    a.land(nothing);
    a.land(nothing2);
    a.put(&[minus_one(RESULT)]);
    for at in [absent, absent2, done, kept] { a.land(at); }
    a.put(&[mov(0, RESULT)]);
    frame.leave(&mut a);
    a.0
}

/// The address of the last error of the system, as Rust counts errors on Windows.
fn errno() -> CompiledFn {
    let (mut a, frame) = Frame::enter(0, 0);
    call(&mut a, kernel("GetLastError"));
    a.address(9, Target::Argv);
    add(&mut a, 9, 9, CODE);
    a.put(&[store(W, 0, 9, 0), mov(0, 9)]);
    frame.leave(&mut a);
    a.0
}

/// strerror(w0) of an error of the system, without the end of the line. The text is kept until the next call.
fn strerror() -> CompiledFn {
    const STATE: u32 = 19;
    const TEXT: u32 = 20;
    let (mut a, frame) = Frame::enter(2, 0);
    a.address(STATE, Target::Argv);
    add(&mut a, TEXT, STATE, MESSAGE);
    // FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS, in the language of the system
    a.put(&[mov_w(2, 0), movz(false, 0, 0x1200, 0), movz(true, 1, 0, 0), movz(false, 3, 0x800, 0)]);
    add(&mut a, 4, STATE, WIDE);
    a.put(&[movz(false, 5, WIDE_ROOM as u32, 0), movz(true, 6, 0, 0)]);
    call(&mut a, kernel("FormatMessageW"));
    a.put(&[mov_w(3, 0), movz(true, 0, 0, 0)]);
    let none = a.skip(cbz(false, 3));
    a.put(&[movz(false, 0, UTF8 as u32, 0), movz(false, 1, 0, 0)]);
    add(&mut a, 2, STATE, WIDE);
    a.put(&[mov(4, TEXT), movz(false, 5, MESSAGE_ROOM as u32 - 1, 0), movz(true, 6, 0, 0), movz(true, 7, 0, 0)]);
    call(&mut a, kernel("WideCharToMultiByte"));
    a.put(&[mov_w(0, 0)]);
    a.land(none);
    // White space at the end goes.
    let trim = a.here();
    let empty = a.skip(cbz(true, 0));
    a.put(&[add_reg(true, 9, TEXT, 0), load(B8, 10, 9, -1), cmp(false, 10, 32)]);
    let end = a.skip(b_cond(HI));
    a.put(&[sub_imm(true, 0, 0, 1)]);
    a.back(B, trim);
    a.land(empty);
    a.land(end);
    a.put(&[mem_reg(Mem::int(0, false, false), ZR, TEXT, 0, false), mov(0, TEXT)]);
    frame.leave(&mut a);
    a.0
}

/// fflush(x0): writes out what waits in the stream for output. 0, or -1 with `errno`; the bytes are gone then.
fn flush() -> CompiledFn {
    const STREAM: u32 = 19;
    let (mut a, frame) = Frame::enter(2, 0);
    a.address(STREAM, Target::Argv);
    add(&mut a, STREAM, STREAM, OUT);
    a.put(&[load(X, 1, STREAM, BEGIN), load(X, 2, STREAM, NEXT), sub_reg(true, 2, 2, 1), movz(false, 0, 0, 0)]);
    let empty = a.skip(cbz(true, 2));
    a.put(&[store(X, 1, STREAM, NEXT), movz(false, 0, 1, 0)]);
    a.import(Import::C(CFn::Write));
    a.put(&[cmp(true, 0, 0), movz(false, 0, 0, 0)]);
    let good = a.skip(b_cond(GE));
    a.put(&[movz(false, 9, 1, 0), store(W, 9, STREAM, FAILED), movn(false, 0, 0, 0)]);
    a.land(good);
    a.land(empty);
    frame.leave(&mut a);
    a.0
}

fn ferror() -> CompiledFn {
    let mut a = Asm::default();
    a.put(&[load(W, 0, 0, FAILED), RET]);
    a.0
}

/// fwrite(x0, 1, x2, stdout): everything up to the last line feed goes out at once, the rest waits.
/// The result is `x2`, or 0 with `errno`.
fn fwrite() -> CompiledFn {
    const FROM: u32 = 19;
    const LEFT: u32 = 20;
    const STREAM: u32 = 21;
    const PART: u32 = 22;
    const ALL: u32 = 23;
    // Adds the PART bytes at FROM to the stream. The jumps are taken if that fails.
    let put = |a: &mut Asm| -> [u32; 2] {
        a.put(&[load(X, 9, STREAM, END), load(X, 10, STREAM, NEXT), sub_reg(true, 9, 9, 10), cmp_reg(true, PART, 9)]);
        let fits = a.skip(b_cond(LS));
        a.import(Import::C(CFn::Flush));
        a.put(&[cmp(false, 0, 0)]);
        let failed = a.skip(b_cond(LT));
        a.put(&[cmp(true, PART, ROOM)]);
        let fits_now = a.skip(b_cond(LS));
        a.put(&[movz(false, 0, 1, 0), mov(1, FROM), mov(2, PART)]);
        a.import(Import::C(CFn::Write));
        a.put(&[cmp(true, 0, 0)]);
        let failed2 = a.skip(b_cond(LT));
        let written = a.skip(B);
        a.land(fits);
        a.land(fits_now);
        a.put(&[load(X, 0, STREAM, NEXT), mov(1, FROM), mov(2, PART)]);
        a.import(Import::C(CFn::Memcpy));
        a.put(&[load(X, 9, STREAM, NEXT), add_reg(true, 9, 9, PART), store(X, 9, STREAM, NEXT)]);
        a.land(written);
        [failed, failed2]
    };
    let (mut a, frame) = Frame::enter(6, 0);
    a.put(&[mov(FROM, 0), mov(LEFT, 2), mov(ALL, 2)]);
    a.address(STREAM, Target::Argv);
    add(&mut a, STREAM, STREAM, OUT);
    // PART = the bytes up to the last line feed
    a.put(&[mov(PART, 2)]);
    let scan = a.here();
    let no_line = a.skip(cbz(true, PART));
    a.put(&[add_reg(true, 9, FROM, PART), load(B8, 10, 9, -1), cmp(false, 10, 10)]);
    let line = a.skip(b_cond(EQ));
    a.put(&[sub_imm(true, PART, PART, 1)]);
    a.back(B, scan);
    a.land(line);
    let failed = put(&mut a);
    a.import(Import::C(CFn::Flush));
    a.put(&[cmp(false, 0, 0)]);
    let failed2 = a.skip(b_cond(LT));
    a.put(&[add_reg(true, FROM, FROM, PART), sub_reg(true, LEFT, LEFT, PART)]);
    a.land(no_line);
    a.put(&[mov(PART, LEFT)]);
    let nothing = a.skip(cbz(true, PART));
    let failed3 = put(&mut a);
    a.land(nothing);
    a.put(&[mov(0, ALL)]);
    let out = a.here();
    frame.leave(&mut a);
    for at in failed.into_iter().chain(failed3).chain([failed2]) { a.land(at); }
    a.put(&[movz(true, 0, 0, 0)]);
    a.back(B, out);
    a.0
}

/// fgetc(stdin): a byte, or -1 at the end of the input and on errors. A console gives UTF-16.
fn fgetc() -> CompiledFn {
    const COUNT: i32 = 0;
    const CONTROL: i32 = 8;
    const STATE: u32 = 19;
    const HANDLE: u32 = 20;
    /// 1 if the last time left half a character, which goes before what comes now.
    const KEPT: u32 = 21;
    /// Where the text in UTF-16 stands.
    const UNITS: u32 = 22;
    let (mut a, frame) = Frame::enter(4, 32);
    a.address(STATE, Target::Argv);
    a.put(&[load(X, 0, STATE, IN + AT), load(X, 9, STATE, IN + STOP), cmp_reg(true, 0, 9)]);
    let there = a.skip(b_cond(NE));
    a.put(&[store(X, ZR, SP, COUNT), movn(false, 0, 9, 0)]);
    let absent = standard(&mut a);
    a.put(&[mov(HANDLE, 0)]);
    add(&mut a, 1, SP, CONTROL);
    call(&mut a, kernel("GetConsoleMode"));
    let console = a.skip(cbnz(false, 0));
    a.put(&[mov(0, HANDLE)]);
    add(&mut a, 1, STATE, INPUT);
    a.put(&[movz(false, 2, INPUT_ROOM as u32, 0)]);
    add(&mut a, 3, SP, COUNT);
    a.put(&[movz(true, 4, 0, 0)]);
    call(&mut a, kernel("ReadFile"));
    let read = a.skip(cbnz(false, 0));
    call(&mut a, kernel("GetLastError"));
    a.put(&[cmp(false, 0, BROKEN_PIPE)]);
    let end = a.skip(b_cond(EQ));
    a.put(&[cmp(false, 0, INVALID_HANDLE)]);
    let end2 = a.skip(b_cond(EQ));
    let failed = a.here();
    a.put(&[movz(false, 9, 1, 0), store(W, 9, STATE, IN + FAILED)]);
    let give = a.skip(B);

    // Ctrl-Z ends the input at once, as in Rust.
    a.land(console);
    a.put(&[movz(false, 9, 16, 0), store(W, 9, SP, CONTROL), store(W, ZR, SP, CONTROL + 4), movz(false, 9, 1 << 10, 1),
        store(W, 9, SP, CONTROL + 8), store(W, ZR, SP, CONTROL + 12)]);
    add(&mut a, UNITS, STATE, WIDE);
    a.put(&[load(H, KEPT, UNITS, HALF - WIDE), store(H, KEPT, UNITS, 0), store(W, ZR, UNITS, HALF - WIDE), cmp(false, KEPT, 0), cset(KEPT, NE)]);
    let again = a.here();
    a.put(&[movz(false, 0, 0, 0)]);
    call(&mut a, kernel("SetLastError"));
    a.put(&[mov(0, HANDLE), add_ext(1, UNITS, KEPT, 1), movz(false, 2, READ_ROOM as u32, 0), sub_reg(false, 2, 2, KEPT)]);
    add(&mut a, 3, SP, COUNT);
    add(&mut a, 4, SP, CONTROL);
    call(&mut a, kernel("ReadConsoleW"));
    a.back(cbz(false, 0), failed);
    a.put(&[load(W, 10, SP, COUNT)]);
    let some = a.skip(cbnz(false, 10));
    // Somebody pressed Ctrl-C, and we are still here.
    call(&mut a, kernel("GetLastError"));
    a.put(&[cmp(false, 0, OPERATION_ABORTED)]);
    a.back(b_cond(EQ), again);
    a.put(&[movz(false, 10, 0, 0)]);
    let counted = a.skip(B);
    a.land(some);
    a.put(&[add_ext(9, UNITS, KEPT, 1), add_ext(9, 9, 10, 1), load(H, 11, 9, -2), cmp(false, 11, 26)]);
    let whole = a.skip(b_cond(NE));
    a.put(&[sub_imm(false, 10, 10, 1)]);
    a.land(whole);
    a.land(counted);
    a.put(&[shifted(ADDS, false, 10, 10, KEPT, LSL, 0)]);
    let end3 = a.skip(b_cond(EQ));
    a.put(&[add_ext(9, UNITS, 10, 1), load(H, 0, 9, -2), logic_imm(AND, false, 11, 0, bitmask(0xFC00, false).unwrap()),
        movz(false, 12, 0xD800, 0), cmp_reg(false, 11, 12)]);
    let whole = a.skip(b_cond(NE));
    a.put(&[store(W, 0, UNITS, HALF - WIDE), subs_imm(false, 10, 10, 1)]);
    let end4 = a.skip(b_cond(EQ));
    a.land(whole);
    // WideCharToMultiByte(UTF8, WC_ERR_INVALID_CHARS, the text, w10, the bytes, their room, 0, 0)
    a.put(&[movz(false, 0, UTF8 as u32, 0), movz(false, 1, 0x80, 0), mov(2, UNITS), mov_w(3, 10)]);
    add(&mut a, 4, STATE, INPUT);
    a.put(&[movz(false, 5, INPUT_ROOM as u32, 0), movz(true, 6, 0, 0), movz(true, 7, 0, 0)]);
    call(&mut a, kernel("WideCharToMultiByte"));
    a.put(&[store(W, 0, SP, COUNT)]);
    a.back(cbz(false, 0), failed);

    a.land(read);
    a.put(&[load(W, 10, SP, COUNT)]);
    let end5 = a.skip(cbz(false, 10));
    add(&mut a, 0, STATE, INPUT);
    a.put(&[add_reg(true, 10, 10, 0), store(X, 10, STATE, IN + STOP)]);
    a.land(there);
    a.put(&[add_imm(true, 9, 0, 1), store(X, 9, STATE, IN + AT), load(B8, 0, 0, 0)]);
    let out = a.here();
    frame.leave(&mut a);
    for at in [absent, end, end2, end3, end4, end5] { a.land(at); }
    a.put(&[store(W, ZR, STATE, IN + FAILED)]);
    a.land(give);
    a.put(&[movn(false, 0, 0, 0)]);
    a.back(B, out);
    a.0
}

/// ungetc(w0, stdin) of the byte that `fgetc` has just given.
fn ungetc() -> CompiledFn {
    let mut a = Asm::default();
    a.address(9, Target::Argv);
    a.put(&[load(X, 10, 9, IN + AT), sub_imm(true, 10, 10, 1), store(X, 10, 9, IN + AT), RET]);
    a.0
}

/// getline(x0: &mut block, x1: &mut its size, stdin): the length, or -1.
fn getline() -> CompiledFn {
    const BLOCK: u32 = 19;
    const SIZE: u32 = 20;
    const STREAM: u32 = 21;
    const LEN: u32 = 22;
    const PART: u32 = 23;
    /// 1 if the part ends with a line feed.
    const LINE: u32 = 24;
    let (mut a, frame) = Frame::enter(6, 16);
    a.put(&[mov(BLOCK, 0), mov(SIZE, 1)]);
    a.address(STREAM, Target::Argv);
    add(&mut a, STREAM, STREAM, IN);
    a.put(&[movz(true, LEN, 0, 0)]);
    let again = a.here();
    a.put(&[load(X, 9, STREAM, AT), load(X, 10, STREAM, STOP), cmp_reg(true, 9, 10)]);
    let there = a.skip(b_cond(NE));
    a.import(Import::C(CFn::Fgetc));
    a.put(&[cmp(false, 0, 0)]);
    let end = a.skip(b_cond(LT));
    a.put(&[load(X, 9, STREAM, AT), sub_imm(true, 9, 9, 1), store(X, 9, STREAM, AT)]);
    a.land(there);
    // PART = bytes up to the line feed, or all
    a.put(&[load(X, 10, STREAM, STOP), movz(true, LINE, 0, 0), mov(PART, 9)]);
    let scan = a.here();
    a.put(&[add_imm(true, PART, PART, 1), load(B8, 11, PART, -1), cmp(false, 11, 10)]);
    let line = a.skip(b_cond(EQ));
    a.put(&[cmp_reg(true, PART, 10)]);
    a.back(b_cond(NE), scan);
    let whole = a.skip(B);
    a.land(line);
    a.put(&[movz(true, LINE, 1, 0)]);
    a.land(whole);
    a.put(&[sub_reg(true, PART, PART, 9), add_reg(true, 0, LEN, PART), add_imm(true, 0, 0, 1), load(X, 11, SIZE, 0), cmp_reg(true, 0, 11)]);
    let room = a.skip(b_cond(LS));
    a.put(&[add_reg(true, 1, 0, 0), add_imm(true, 1, 1, 128), store(X, 1, SP, 0), load(X, 0, BLOCK, 0)]);
    a.import(Import::C(CFn::Realloc));
    let none = a.skip(cbz(true, 0));
    a.put(&[store(X, 0, BLOCK, 0), load(X, 1, SP, 0), store(X, 1, SIZE, 0)]);
    a.land(room);
    a.put(&[load(X, 0, BLOCK, 0), add_reg(true, 0, 0, LEN), load(X, 1, STREAM, AT), mov(2, PART)]);
    a.import(Import::C(CFn::Memcpy));
    a.put(&[load(X, 9, STREAM, AT), add_reg(true, 9, 9, PART), store(X, 9, STREAM, AT), add_reg(true, LEN, LEN, PART)]);
    a.back(cbz(true, LINE), again);
    let finish = a.here();
    a.put(&[load(X, 9, BLOCK, 0), mem_reg(Mem::int(0, false, false), ZR, 9, LEN, false)]);
    let out = a.here();
    a.put(&[mov(0, LEN)]);
    frame.leave(&mut a);
    // The last line may lack its line feed.
    a.land(end);
    a.put(&[load(W, 9, STREAM, FAILED)]);
    let failed = a.skip(cbnz(false, 9));
    a.back(cbnz(true, LEN), finish);
    a.land(failed);
    a.land(none);
    a.put(&[minus_one(LEN)]);
    a.back(B, out);
    a.0
}

/// clock_gettime(w0, x1): 0 is the time of the day, everything else a clock that never goes back.
fn clock_gettime() -> CompiledFn {
    const TO: u32 = 19;
    let (mut a, frame) = Frame::enter(2, 16);
    a.put(&[mov(TO, 1), mov_w(9, 0), add_imm(true, 0, SP, 0)]);
    let steady = a.skip(cbnz(false, 9));
    call(&mut a, kernel("GetSystemTimePreciseAsFileTime"));
    a.put(&[load(X, 0, SP, 0)]);
    // From 1601 to 1970 in steps of 100 ns
    number(&mut a, 9, 116_444_736_000_000_000);
    a.put(&[sub_reg(true, 0, 0, 9)]);
    number(&mut a, 10, 10_000_000);
    let split = a.skip(B);
    a.land(steady);
    call(&mut a, kernel("QueryPerformanceCounter"));
    a.put(&[add_imm(true, 0, SP, 8)]);
    call(&mut a, kernel("QueryPerformanceFrequency"));
    a.put(&[load(X, 0, SP, 0), load(X, 10, SP, 8)]);
    a.land(split);
    // x0 counts from 0 on, x10 is the number of steps in a second
    a.put(&[udiv(true, 11, 0, 10), msub(true, 12, 11, 10, 0), store(X, 11, TO, 0)]);
    number(&mut a, 13, 1_000_000_000);
    a.put(&[madd(true, 12, 12, 13, ZR), udiv(true, 12, 12, 10), store(X, 12, TO, 8), movz(false, 0, 0, 0)]);
    frame.leave(&mut a);
    a.0
}

fn exit() -> CompiledFn {
    let (mut a, _) = Frame::enter(2, 0);
    a.put(&[mov_w(19, 0)]);
    a.import(Import::C(CFn::Flush));
    a.put(&[mov_w(0, 19)]);
    call(&mut a, kernel("ExitProcess"));
    a.put(&[brk(1)]);
    a.0
}

/// As `std::process::abort` of Rust: nothing is written out, the code is 0xC0000409.
pub(crate) fn abort() -> CompiledFn {
    let mut a = Asm::default();
    // FAST_FAIL_FATAL_APP_EXIT, and what `__fastfail` is on ARM64
    a.put(&[movz(false, 0, 7, 0), brk(0xF003), brk(1)]);
    a.0
}

/// mmap(x0, x1, ..) of memory without a file: at `x0` if that is free, else elsewhere. -1 if there is none.
fn mmap() -> CompiledFn {
    let (mut a, frame) = Frame::enter(2, 0);
    a.put(&[mov(19, 0), mov(20, 1)]);
    let again = a.here();
    // MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE
    a.put(&[mov(0, 19), mov(1, 20), movz(false, 2, 0x3000, 0), movz(false, 3, 4, 0)]);
    call(&mut a, kernel("VirtualAlloc"));
    let got = a.skip(cbnz(true, 0));
    a.put(&[mov(9, 19), movz(true, 19, 0, 0)]);
    a.back(cbnz(true, 9), again);
    a.put(&[minus_one(0)]);
    a.land(got);
    frame.leave(&mut a);
    a.0
}

/// `__stdio_common_vsprintf(STANDARD, x1, x2, x3, 0, x5)`: length in `x0`, negative on errors.
fn vsprintf(a: &mut Asm) {
    a.put(&[movz(false, 0, STANDARD as u32, 0), movz(true, 4, 0, 0)]);
    call(a, ucrt("__stdio_common_vsprintf"));
    a.put(&[sxtw(0, 0)]);
}

/// snprintf(x0, x1, x2, w3, d0), which is all that the runtime asks for.
fn snprintf() -> CompiledFn {
    let (mut a, frame) = Frame::enter(0, 16);
    a.put(&[str_x(3, SP, 0), mem_imm(Mem::float(3, false), 0, SP, 8).unwrap(), add_imm(true, 5, SP, 0), mov(3, 2), mov(2, 1), mov(1, 0)]);
    vsprintf(&mut a);
    frame.leave(&mut a);
    a.0
}

/// printf(x0, ..), or dprintf(w0, x1, ..): the length, or -1 with `errno`. The arguments come as Linux passes them:
/// whole numbers and addresses in the x registers that follow and then on the stack, decimals in d0 to d7. Which
/// is which stands in the format, so that is read here.
fn print(to_file: bool) -> CompiledFn {
    /// The arguments in a row, as `__stdio_common_vsprintf` wants them.
    const ROW: i32 = 0;
    const MOST: i32 = 16;
    const WHOLE: i32 = ROW + 8 * MOST;
    const DECIMALS: i32 = WHOLE + 8 * 10;
    const TEXT: i32 = DECIMALS + 8 * 8;
    const SIZE: i32 = 1024;
    const FORMAT: u32 = 19;
    const LEN: u32 = 20;
    const BLOCK: u32 = 21;
    const FILE: u32 = 22;
    const FROM: u32 = 23;
    let (mut a, frame) = Frame::enter(6, (TEXT + SIZE) as u32);
    a.put(&[mov_w(FILE, 0), mov(FORMAT, if to_file { 1 } else { 0 }), movz(true, BLOCK, 0, 0)]);
    for r in 1..8 { a.put(&[store(X, r, SP, WHOLE + 8 * (r as i32 - 1))]) }
    // What did not fit into registers: at most two, at the sp of the caller.
    a.put(&[load(X, 9, FP, frame.size()), load(X, 10, FP, frame.size() + 8), store(X, 9, SP, WHOLE + 56), store(X, 10, SP, WHOLE + 64)]);
    for r in 0..8 { a.put(&[mem_imm(Mem::float(3, false), r, SP, (DECIMALS + 8 * r as i32) as i64).unwrap()]) }
    // x9 = where the format is read, x10 = the next place in the row and x12 its end, x11 and x13 = the next whole
    // number and the next decimal.
    a.put(&[mov(9, FORMAT), add_imm(true, 10, SP, ROW as u32), add_imm(true, 12, SP, WHOLE as u32),
        add_imm(true, 11, SP, (WHOLE + if to_file { 8 } else { 0 }) as u32), add_imm(true, 13, SP, DECIMALS as u32)]);
    let next = mem_post(B8, 14, 9, 1);
    let take = |a: &mut Asm, from: u32| -> u32 {
        a.put(&[cmp_reg(true, 10, 12)]);
        let full = a.skip(b_cond(HS));
        a.put(&[mem_post(X, 15, from, 8), mem_post(Mem::int(3, false, false), 15, 10, 8)]);
        full
    };
    let text = a.here();
    a.put(&[next]);
    let end = a.skip(cbz(false, 14));
    a.put(&[cmp(false, 14, b'%' as i32)]);
    a.back(b_cond(NE), text);
    a.put(&[next, cmp(false, 14, b'%' as i32)]);
    a.back(b_cond(EQ), text);
    // Inside of `%..`: w14 is a flag, a digit, a size or the letter that ends it.
    let inside = a.here();
    let end2 = a.skip(cbz(false, 14));
    a.put(&[cmp(false, 14, b'*' as i32)]);
    let no_star = a.skip(b_cond(NE));
    let full = take(&mut a, 11);
    let on = a.skip(B);
    a.land(no_star);
    a.put(&[logic_imm(ORR, false, 15, 14, bitmask(0x20, false).unwrap()), sub_imm(false, 16, 15, b'a' as u32), cmp(false, 16, 25)]);
    let no_letter = a.skip(b_cond(HI));
    // Sizes: h, j, l, t, z
    let mut sizes = vec![];
    for c in *b"hjltz" {
        a.put(&[cmp(false, 15, c as i32)]);
        sizes.push(a.skip(b_cond(EQ)));
    }
    // Decimals: a, e, f, g
    // Without flags after an `a`, which also means "lower or the same".
    a.put(&[cmp(false, 15, b'a' as i32), sub_imm(false, 16, 15, b'e' as u32), ccmp_imm(false, 16, 2, NE)]);
    let decimal = a.skip(b_cond(LS));
    let full2 = take(&mut a, 11);
    a.back(B, text);
    a.land(decimal);
    let full3 = take(&mut a, 13);
    a.back(B, text);
    a.land(on);
    a.land(no_letter);
    for at in sizes { a.land(at) }
    a.put(&[next]);
    a.back(B, inside);
    for at in [end, end2, full, full2, full3] { a.land(at) }

    add(&mut a, FROM, SP, TEXT);
    a.put(&[mov(1, FROM), movz(false, 2, SIZE as u32, 0), mov(3, FORMAT), add_imm(true, 5, SP, ROW as u32)]);
    vsprintf(&mut a);
    a.put(&[mov(LEN, 0), cmp(true, LEN, 0)]);
    let failed = a.skip(b_cond(LT));
    a.put(&[cmp(true, LEN, SIZE)]);
    let short = a.skip(b_cond(LO));
    // Once more, into a block that is large enough.
    a.put(&[add_imm(true, 0, LEN, 1)]);
    call(&mut a, ucrt("malloc"));
    let failed2 = a.skip(cbz(true, 0));
    a.put(&[mov(BLOCK, 0), mov(FROM, 0), mov(1, 0), add_imm(true, 2, LEN, 1), mov(3, FORMAT), add_imm(true, 5, SP, ROW as u32)]);
    vsprintf(&mut a);
    a.land(short);
    if to_file {
        a.put(&[mov_w(0, FILE), mov(1, FROM), mov(2, LEN)]);
        a.import(Import::C(CFn::Write));
    } else {
        a.put(&[mov(0, FROM), movz(false, 1, 1, 0), mov(2, LEN)]);
        a.import(Import::C(CFn::Fwrite));
    }
    a.put(&[cmp_reg(true, 0, LEN)]);
    let failed3 = a.skip(b_cond(NE));
    let done = a.skip(B);
    for at in [failed, failed2, failed3] { a.land(at); }
    a.put(&[minus_one(LEN)]);
    a.land(done);
    a.put(&[mov(0, BLOCK)]);
    call(&mut a, ucrt("free"));
    a.put(&[mov(0, LEN)]);
    frame.leave(&mut a);
    a.0
}

/// Where Windows starts the program.
pub(crate) fn start() -> CompiledFn {
    let (mut a, _) = Frame::enter(0, 16);
    // As in Rust: room to tell that the stack is full, which takes more than Windows keeps when a processor has many registers.
    a.put(&[movz(false, 9, 0x5000, 0), store(W, 9, SP, 0), add_imm(true, 0, SP, 0)]);
    call(&mut a, kernel("SetThreadStackGuarantee"));
    a.address(9, Target::Argv);
    add(&mut a, 10, 9, IN);
    a.put(&[store(X, 10, 9, STDIN)]);
    add(&mut a, 10, 9, OUT);
    a.put(&[store(X, 10, 9, STDOUT)]);
    add(&mut a, 10, 9, BUFFER);
    for field in [BEGIN, NEXT, FIRST] { a.put(&[store(X, 10, 9, OUT + field)]) }
    add(&mut a, 10, 9, BUFFER + ROOM);
    a.put(&[store(X, 10, 9, OUT + END)]);
    a.call(Target::Main);
    a.put(&[movz(false, 0, 0, 0)]);
    a.import(Import::Exit);
    a.put(&[brk(1)]);
    a.0
}
