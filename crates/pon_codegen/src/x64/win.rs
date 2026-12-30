//! What Windows has instead of the C library of Unix, for x86-64.
//!
//! Pon's own code keeps the System V convention on Windows too: functions, runtime, allocator and both
//! code generators are the same as for Linux. Only here do both worlds meet: every `Import` that a
//! program uses gets a function of its own (`shims`), which is called as on Linux and calls Windows in its
//! way: arguments in `rcx, rdx, r8, r9` or `xmm0..3` by position, the others at `[rsp + 32..]`, and 32 bytes
//! for the callee at `[rsp]`. What a function of Windows may change (`rax, rcx, rdx, r8..r11, xmm0..5`) is a
//! part of what one of System V may change.
//!
//! Output does not go through the buffers of ucrtbase.dll, which knows no buffering by lines. `Target::Argv`
//! is the start of `WIN_STATE` bytes of zeros: our own state, with the two streams laid out like those of
//! glibc, whose fields the library reads and writes.
use crate::x64::enc::*;
use crate::x64::runtime::XAsm;
use pon_ir::*;

/// Room for 8 bytes, in which the library keeps where the arguments of the program stand.
const ARGV: i32 = 0;
/// The variables `stdin` and `stdout`: addresses of the streams.
const STDIN: i32 = 8;
const STDOUT: i32 = 16;
/// For output and errors: up to three bytes of a character for the console that is not whole yet, and how many.
const PARTS: i32 = 24;
const IN: i32 = PARTS + 16;
const OUT: i32 = IN + STREAM;
const STREAM: i32 = 88;
const BUFFER: i32 = OUT + STREAM;
const ROOM: i32 = 4096;
const INPUT: i32 = BUFFER + ROOM;
const INPUT_ROOM: i32 = 8192;
/// A text in UTF-16, on its way from a console.
const WIDE: i32 = INPUT + INPUT_ROOM;
/// As many as Rust asks a console for at once.
const READ_ROOM: i32 = 2730;
/// The first half of a character that came at the end of what a console gave.
const HALF: i32 = WIDE + 2 * READ_ROOM;
#[path = "win_thread.rs"]
mod win_thread;
const TLS_EXIT: i32 = HALF + 4;
const STDERR: i32 = TLS_EXIT + 8;
/// Critical sections: those of input, output and errors, and one for whoever ends the program.
const LOCKS: i32 = STDERR + 8;
const LOCK: i32 = 40;
const LOCK_OUT: i32 = LOCKS + LOCK;
const LOCK_EXIT: i32 = LOCKS + 3 * LOCK;
const _: () = assert!(LOCK_EXIT + LOCK == WIN_STATE as i32);
const UTF8: i32 = 65001;
const INVALID_HANDLE: i32 = 6;
const NO_UNICODE: i32 = 1113;
const BROKEN_PIPE: i32 = 109;
const OPERATION_ABORTED: i32 = 995;
// Fields of a stream.
const AT: i32 = 8;
const STOP: i32 = 16;
const BEGIN: i32 = 32;
const NEXT: i32 = 40;
const FIRST: i32 = 56;
const END: i32 = 64;
const FAILED: i32 = 72;

const INTS: [u8; 6] = [RDI, RSI, RDX, RCX, R8, R9];
const WIN_INTS: [u8; 4] = [RCX, RDX, R8, R9];

fn ucrt(name: &'static str) -> WinFn { WinFn { dll: Dll::Ucrt, name } }
fn kernel(name: &'static str) -> WinFn { WinFn { dll: Dll::Kernel32, name } }

/// `call [address of f]`. The caller has aligned the stack and left 32 bytes at its top.
fn call(a: &mut XAsm, f: WinFn) {
    call_mem(a.buf(), Mem::rip(0));
    let at = a.here() - 4;
    a.0.relocs.push(Reloc { at: at as u32, kind: RelocKind::RipRel32, target: Target::Win(f) });
}

/// Functions that are the same but for the convention, with the types of their parameters.
fn same(i: Import) -> Option<(&'static str, &'static [Ty])> {
    use Ty::*;
    Some(match i {
        Import::Strtod => ("strtod", &[Usize, Usize]),
        Import::Fmod => ("fmod", &[F64, F64]),
        Import::Floor => ("floor", &[F64]),
        Import::Ceil => ("ceil", &[F64]),
        Import::Trunc => ("trunc", &[F64]),
        Import::Round => ("round", &[F64]),
        Import::FmaF => ("fmaf", &[F32, F32, F32]),
        Import::C(c) => {
            let name = match c {
                CFn::Getpid => "_getpid",
                // Only the allocator asks for a variable here.
                CFn::Getenv => "getenv",
                CFn::Malloc => "malloc", CFn::Calloc => "calloc", CFn::Realloc => "realloc", CFn::Free => "free",
                CFn::Memcpy => "memcpy", CFn::Memmove => "memmove", CFn::Memset => "memset", CFn::Memcmp => "memcmp",
                CFn::Strtod => "strtod", CFn::Strtof => "strtof",
                CFn::Pow => "pow", CFn::Sin => "sin", CFn::Cos => "cos", CFn::Tan => "tan", CFn::Atan2 => "atan2",
                CFn::Exp => "exp", CFn::Ln => "log", CFn::Log2 => "log2", CFn::Log10 => "log10",
                CFn::Asin => "asin", CFn::Acos => "acos", CFn::Atan => "atan", CFn::Sinh => "sinh", CFn::Cosh => "cosh", CFn::Tanh => "tanh", CFn::Asinh => "asinh", CFn::Acosh => "acosh",
                CFn::Exp2 => "exp2", CFn::ExpM1 => "expm1", CFn::Ln1p => "log1p", CFn::Cbrt => "cbrt", CFn::Hypot => "_hypot", CFn::Fma => "fma",
                CFn::PowF => "powf", CFn::SinF => "sinf", CFn::CosF => "cosf", CFn::TanF => "tanf", CFn::Atan2F => "atan2f",
                CFn::ExpF => "expf", CFn::LnF => "logf", CFn::Log2F => "log2f", CFn::Log10F => "log10f",
                CFn::AsinF => "asinf", CFn::AcosF => "acosf", CFn::AtanF => "atanf", CFn::SinhF => "sinhf", CFn::CoshF => "coshf", CFn::TanhF => "tanhf", CFn::AsinhF => "asinhf", CFn::AcoshF => "acoshf",
                CFn::Exp2F => "exp2f", CFn::ExpM1F => "expm1f", CFn::Ln1pF => "log1pf", CFn::CbrtF => "cbrtf", CFn::HypotF => "_hypotf",
                _ => return None,
            };
            return Some((name, c.sig().0));
        }
        _ => return None,
    })
}

/// Everything that programs can call, in the order of `Import::ALL`.
pub fn shims() -> Vec<(Import, CompiledFn)> {
    Import::ALL.into_iter().filter_map(|i| Some((i, shim(i)?))).collect()
}

fn shim(i: Import) -> Option<CompiledFn> {
    if let Some((name, params)) = same(i) { return Some(convert(ucrt(name), params)) }
    if let Import::C(c) = i && let Some((dll, name, n)) = c.windows() { return Some(if n > 6 { spread(WinFn { dll, name }, n) } else { convert(WinFn { dll, name }, c.sig().0) }) }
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
            CFn::StrerrorR => strerror(),
            CFn::Write => write(),
            CFn::Fgetc => fgetc(),
            CFn::Ungetc => ungetc(),
            CFn::PosixGetline => getline(),
            CFn::ClockGetTime => clock_gettime(),
            CFn::Mmap => mmap(),
            CFn::Abort => abort(),
            c => return win_thread::shim(c),
        },
        _ => return None,
    })
}

/// Calls `f` with the arguments moved to where Windows looks for them.
fn convert(f: WinFn, params: &[Ty]) -> CompiledFn {
    let mut a = XAsm::default();
    let frame = 40 + 8 * params.len().saturating_sub(4).next_multiple_of(2) as i32;
    alu_ri(a.buf(), Alu::Sub, true, RSP, frame);
    // Position of each parameter among those of its kind.
    let mut counts = [0usize; 2];
    let from: Vec<usize> = params.iter().map(|t| { let n = &mut counts[t.is_float() as usize]; *n += 1; *n - 1 }).collect();
    // From the last to the first, no register is written before it is read.
    for (k, t) in params.iter().enumerate().rev() {
        match (t.is_float(), k < 4) {
            (false, false) => mov_mr(a.buf(), true, Mem::base(RSP, 8 * k as i32), INTS[from[k]]),
            (false, true) => mov_rr(a.buf(), true, WIN_INTS[k], INTS[from[k]]),
            (true, true) if from[k] != k => movaps_rr(a.buf(), k as u8, from[k] as u8),
            (true, true) => {}
            (true, false) => movsd_mr(a.buf(), Mem::base(RSP, 8 * k as i32), from[k] as u8),
        }
    }
    call(&mut a, f);
    alu_ri(a.buf(), Alu::Add, true, RSP, frame);
    ret(a.buf());
    a.0
}

/// Calls `f` with the `n` arguments that stand in the array at rdi.
fn spread(f: WinFn, n: usize) -> CompiledFn {
    let mut a = XAsm::default();
    let frame = 40 + 8 * (n - 4).next_multiple_of(2) as i32;
    alu_ri(a.buf(), Alu::Sub, true, RSP, frame);
    for k in 4..n {
        mov_rm(a.buf(), true, RAX, Mem::base(RDI, 8 * k as i32));
        mov_mr(a.buf(), true, Mem::base(RSP, 8 * k as i32), RAX);
    }
    for (k, r) in WIN_INTS.into_iter().enumerate() { mov_rm(a.buf(), true, r, Mem::base(RDI, 8 * k as i32)) }
    call(&mut a, f);
    alu_ri(a.buf(), Alu::Add, true, RSP, frame);
    ret(a.buf());
    a.0
}

fn zero() -> CompiledFn {
    let mut a = XAsm::default();
    alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
    ret(a.buf());
    a.0
}

/// The address of a variable. Changes only `rax`.
fn state(offset: i32) -> CompiledFn {
    let mut a = XAsm::default();
    a.addr(RAX, Target::Argv);
    if offset != 0 { lea(a.buf(), true, RAX, Mem::base(RAX, offset)); }
    ret(a.buf());
    a.0
}

/// The handle of a standard stream: rax = GetStdHandle(ecx). The jump is taken where the program has none.
fn standard(a: &mut XAsm) -> usize {
    call(a, kernel("GetStdHandle"));
    lea(a.buf(), true, RCX, Mem::base(RAX, 1));
    alu_ri(a.buf(), Alu::Cmp, true, RCX, 1); // 0 or -1
    a.skip_jcc(Cc::BE)
}

/// write(edi: 1, 2 or a handle, rsi, rdx) that goes on until all is written: `rdx`, or -1 with `errno`. A console gets UTF-16.
/// No handle is 1 or 2. `pon test` gives one to the program for the messages of panics.
/// As in Rust, everything goes well where there is no such stream, and a console takes nothing but UTF-8, whose
/// characters may come in parts.
fn write() -> CompiledFn {
    const DONE: i32 = 48;
    const PART: i32 = 56;
    const TEXT: i32 = 80;
    const PENDING: i32 = 64;
    const ROOM: i32 = 1024;
    // MultiByteToWideChar(UTF8, MB_ERR_INVALID_CHARS, r8, r9, rsp + TEXT, ROOM)
    let to_wide = |a: &mut XAsm| {
        lea(a.buf(), true, RAX, Mem::base(RSP, TEXT));
        mov_mr(a.buf(), true, Mem::base(RSP, 32), RAX);
        mov_mi(a.buf(), true, Mem::base(RSP, 40), ROOM);
        mov_imm32(a.buf(), false, RDX, 8);
        mov_imm32(a.buf(), false, RCX, UTF8);
        call(a, kernel("MultiByteToWideChar"));
        test_rr(a.buf(), false, RAX, RAX);
    };
    // Does ecx, the first byte of a character, ask for more than r9 bytes? Then the second jump is taken, and the first
    // one if no character of several bytes begins like this.
    let more = |a: &mut XAsm| {
        lea(a.buf(), false, RAX, Mem::base(RCX, -0xC2));
        alu_ri(a.buf(), Alu::Cmp, false, RAX, 0xF4 - 0xC2);
        let one = a.skip_jcc(Cc::A);
        mov_imm32(a.buf(), false, RAX, 2);
        alu_ri(a.buf(), Alu::Cmp, false, RCX, 0xE0);
        let two = a.skip_jcc(Cc::B);
        mov_imm32(a.buf(), false, RAX, 3);
        alu_ri(a.buf(), Alu::Cmp, false, RCX, 0xF0);
        let three = a.skip_jcc(Cc::B);
        mov_imm32(a.buf(), false, RAX, 4);
        a.land(two);
        a.land(three);
        alu_rr(a.buf(), Alu::Cmp, false, R9, RAX);
        (one, a.skip_jcc(Cc::B))
    };
    let mut a = XAsm::default();
    for r in [RBX, R12, R13, R14, R15] { push(a.buf(), r); }
    alu_ri(a.buf(), Alu::Sub, true, RSP, TEXT + 2 * ROOM);
    mov_rr(a.buf(), true, RBX, RSI);
    mov_rr(a.buf(), true, R12, RDX);
    mov_rr(a.buf(), true, R14, RDX);
    a.addr(RAX, Target::Argv);
    lea(a.buf(), true, RAX, Mem::index(RAX, RDI, 3, PARTS - 8));
    mov_mr(a.buf(), true, Mem::base(RSP, PENDING), RAX);
    mov_rr(a.buf(), false, RAX, RDI);
    alu_ri(a.buf(), Alu::Cmp, false, RDI, 2);
    let handle = a.skip_jcc(Cc::A);
    mov_imm32(a.buf(), false, RCX, -10);
    alu_rr(a.buf(), Alu::Sub, false, RCX, RDI);
    let absent = standard(&mut a);
    a.land(handle);
    mov_rr(a.buf(), true, R13, RAX);
    mov_rr(a.buf(), true, RCX, RAX);
    lea(a.buf(), true, RDX, Mem::base(RSP, DONE));
    call(&mut a, kernel("GetConsoleMode"));
    mov_rr(a.buf(), false, R15, RAX);
    let again = a.here();
    test_rr(a.buf(), true, R12, R12);
    let done = a.skip_jcc(Cc::E);
    test_rr(a.buf(), false, R15, R15);
    let console = a.skip_jcc(Cc::NE);
    mov_imm32(a.buf(), false, R8, 0x4000_0000);
    alu_rr(a.buf(), Alu::Cmp, true, R12, R8);
    cmovcc(a.buf(), Cc::B, true, R8, R12);
    mov_rr(a.buf(), true, RCX, R13);
    mov_rr(a.buf(), true, RDX, RBX);
    lea(a.buf(), true, R9, Mem::base(RSP, DONE));
    mov_mi(a.buf(), true, Mem::base(RSP, 32), 0);
    call(&mut a, kernel("WriteFile"));
    test_rr(a.buf(), false, RAX, RAX);
    let failed = a.skip_jcc(Cc::E);
    mov_rm(a.buf(), false, RAX, Mem::base(RSP, DONE));
    let next = a.here();
    test_rr(a.buf(), false, RAX, RAX);
    let nothing = a.skip_jcc(Cc::E);
    alu_rr(a.buf(), Alu::Add, true, RBX, RAX);
    alu_rr(a.buf(), Alu::Sub, true, R12, RAX);
    a.back_jmp(again);

    a.land(console);
    mov_rm(a.buf(), true, R8, Mem::base(RSP, PENDING));
    mov_rm(a.buf(), false, R9, Mem::base(R8, 4));
    test_rr(a.buf(), false, R9, R9);
    let none = a.skip_jcc(Cc::E);
    // One more byte for the character that is not whole.
    movzx_rm8(a.buf(), RCX, Mem::base(RBX, 0));
    mov_mr8(a.buf(), Mem::index(R8, R9, 0, 0), RCX);
    alu_ri(a.buf(), Alu::Add, false, R9, 1);
    mov_mr(a.buf(), false, Mem::base(R8, 4), R9);
    alu_ri(a.buf(), Alu::And, false, RCX, 0xC0);
    alu_ri(a.buf(), Alu::Cmp, false, RCX, 0x80);
    let other = a.skip_jcc(Cc::NE);
    alu_ri(a.buf(), Alu::Add, true, RBX, 1);
    alu_ri(a.buf(), Alu::Sub, true, R12, 1);
    movzx_rm8(a.buf(), RCX, Mem::base(R8, 0));
    let (never, less) = more(&mut a);
    a.land(never);
    a.land(other);
    mov_mi(a.buf(), false, Mem::base(R8, 4), 0);
    mov_mi(a.buf(), true, Mem::base(RSP, PART), 0);
    to_wide(&mut a);
    let failed3 = a.skip_jcc(Cc::E);
    let put = a.skip_jmp();
    a.land(less);
    a.back_jmp(again);

    a.land(none);
    mov_rr(a.buf(), true, R9, R12);
    alu_ri(a.buf(), Alu::Cmp, true, R9, ROOM);
    let all = a.skip_jcc(Cc::BE);
    // No character is cut: the next part does not begin with 0b10xxxxxx.
    mov_imm32(a.buf(), false, R9, ROOM + 1);
    let back = a.here();
    alu_ri(a.buf(), Alu::Sub, true, R9, 1);
    alu_ri(a.buf(), Alu::Cmp, true, R9, ROOM - 4);
    let odd = a.skip_jcc(Cc::E);
    movzx_rm8(a.buf(), RAX, Mem::index(RBX, R9, 0, 0));
    alu_ri(a.buf(), Alu::And, false, RAX, 0xC0);
    alu_ri(a.buf(), Alu::Cmp, false, RAX, 0x80);
    a.back_jcc(Cc::E, back);
    a.land(odd);
    a.land(all);
    let shorter = a.here();
    mov_mr(a.buf(), true, Mem::base(RSP, PART), R9);
    mov_rr(a.buf(), true, R8, RBX);
    to_wide(&mut a);
    let good = a.skip_jcc(Cc::NE);
    // What is right before the fault goes out.
    mov_rm(a.buf(), true, R9, Mem::base(RSP, PART));
    alu_ri(a.buf(), Alu::Sub, true, R9, 1);
    a.back_jcc(Cc::NE, shorter);
    // Up to three bytes of a character that goes on with the next output are kept.
    mov_rr(a.buf(), true, R9, R12);
    alu_ri(a.buf(), Alu::Cmp, true, R9, 3);
    let failed2 = a.skip_jcc(Cc::A);
    movzx_rm8(a.buf(), RCX, Mem::base(RBX, 0));
    let (failed4, begun) = more(&mut a);
    let failed5 = a.skip_jmp();
    a.land(begun);
    mov_rm(a.buf(), true, R8, Mem::base(RSP, PENDING));
    mov_mr(a.buf(), false, Mem::base(R8, 4), R9);
    let keep = a.here();
    alu_ri(a.buf(), Alu::Sub, true, R9, 1);
    let kept = a.skip_jcc(Cc::S);
    movzx_rm8(a.buf(), RAX, Mem::index(RBX, R9, 0, 0));
    mov_mr8(a.buf(), Mem::index(R8, R9, 0, 0), RAX);
    test_rr(a.buf(), true, R9, R9);
    a.back_jcc(Cc::E, keep);
    // The others begin with the bits 10.
    alu_ri(a.buf(), Alu::And, false, RAX, 0xC0);
    alu_ri(a.buf(), Alu::Cmp, false, RAX, 0x80);
    a.back_jcc(Cc::E, keep);
    mov_mi(a.buf(), false, Mem::base(R8, 4), 0);
    let failed7 = a.skip_jmp();

    a.land(good);
    a.land(put);
    mov_rr(a.buf(), false, R8, RAX);
    mov_rr(a.buf(), true, RCX, R13);
    lea(a.buf(), true, RDX, Mem::base(RSP, TEXT));
    lea(a.buf(), true, R9, Mem::base(RSP, DONE));
    mov_mi(a.buf(), true, Mem::base(RSP, 32), 0);
    call(&mut a, kernel("WriteConsoleW"));
    test_rr(a.buf(), false, RAX, RAX);
    let failed6 = a.skip_jcc(Cc::E);
    mov_rm(a.buf(), false, RAX, Mem::base(RSP, PART));
    test_rr(a.buf(), false, RAX, RAX);
    a.back_jcc(Cc::E, again);
    a.back_jmp(next);

    for at in [failed2, failed3, failed4, failed5, failed7] { a.land(at); }
    mov_imm32(a.buf(), false, RCX, NO_UNICODE);
    call(&mut a, kernel("SetLastError"));
    a.land(failed);
    a.land(failed6);
    call(&mut a, kernel("GetLastError"));
    alu_ri(a.buf(), Alu::Cmp, false, RAX, INVALID_HANDLE);
    let absent2 = a.skip_jcc(Cc::E);
    a.land(nothing);
    mov_imm32(a.buf(), true, R14, -1);
    for at in [absent, absent2, done, kept] { a.land(at); }
    mov_rr(a.buf(), true, RAX, R14);
    alu_ri(a.buf(), Alu::Add, true, RSP, TEXT + 2 * ROOM);
    for r in [R15, R14, R13, R12, RBX] { pop(a.buf(), r); }
    ret(a.buf());
    a.0
}

/// The address of the last error of the system, as Rust counts errors on Windows.
fn errno() -> CompiledFn {
    let mut a = XAsm::default();
    alu_ri(a.buf(), Alu::Sub, true, RSP, 40);
    call(&mut a, kernel("GetLastError"));
    mov_mr(a.buf(), false, Mem::base(RSP, 32), RAX);
    // Each thread has a place of its own there.
    call(&mut a, ucrt("_errno"));
    mov_rm(a.buf(), false, RCX, Mem::base(RSP, 32));
    mov_mr(a.buf(), false, Mem::base(RAX, 0), RCX);
    alu_ri(a.buf(), Alu::Add, true, RSP, 40);
    ret(a.buf());
    a.0
}

/// strerror_r(edi, rsi, rdx). Keep the destination and size across both Win64 calls.
fn strerror() -> CompiledFn {
    // For the text in UTF-16
    const TEXT: i32 = 80;
    const ROOM: i32 = 1024;
    let mut a = XAsm::default();
    push(a.buf(), RBX);
    alu_ri(a.buf(), Alu::Sub, true, RSP, TEXT + 2 * ROOM);
    mov_mr(a.buf(), true, Mem::base(RSP, 64), RSI);
    mov_mr(a.buf(), true, Mem::base(RSP, 72), RDX);
    mov_rr(a.buf(), false, R8, RDI);
    mov_imm32(a.buf(), false, RCX, 0x1200); // FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS
    alu_rr(a.buf(), Alu::Xor, false, RDX, RDX);
    mov_imm32(a.buf(), false, R9, 0x800); // the language of the system
    lea(a.buf(), true, RAX, Mem::base(RSP, TEXT));
    mov_mr(a.buf(), true, Mem::base(RSP, 32), RAX);
    mov_mi(a.buf(), true, Mem::base(RSP, 40), ROOM);
    mov_mi(a.buf(), true, Mem::base(RSP, 48), 0);
    call(&mut a, kernel("FormatMessageW"));
    mov_rr(a.buf(), false, R9, RAX);
    alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
    test_rr(a.buf(), false, R9, R9);
    let none = a.skip_jcc(Cc::E);
    mov_imm32(a.buf(), false, RCX, UTF8);
    alu_rr(a.buf(), Alu::Xor, false, RDX, RDX);
    lea(a.buf(), true, R8, Mem::base(RSP, TEXT));
    mov_rm(a.buf(), true, RAX, Mem::base(RSP, 64));
    mov_mr(a.buf(), true, Mem::base(RSP, 32), RAX);
    mov_rm(a.buf(), true, RAX, Mem::base(RSP, 72));
    alu_ri(a.buf(), Alu::Sub, true, RAX, 1);
    mov_mr(a.buf(), true, Mem::base(RSP, 40), RAX);
    mov_mi(a.buf(), true, Mem::base(RSP, 48), 0);
    mov_mi(a.buf(), true, Mem::base(RSP, 56), 0);
    call(&mut a, kernel("WideCharToMultiByte"));
    mov_rr(a.buf(), false, RAX, RAX);
    a.land(none);
    mov_rm(a.buf(), true, RBX, Mem::base(RSP, 64));
    // White space at the end goes.
    let trim = a.here();
    test_rr(a.buf(), true, RAX, RAX);
    let empty = a.skip_jcc(Cc::E);
    alu8_mi(a.buf(), Alu::Cmp, Mem::index(RBX, RAX, 0, -1), 32);
    let end = a.skip_jcc(Cc::A);
    alu_ri(a.buf(), Alu::Sub, true, RAX, 1);
    a.back_jmp(trim);
    a.land(empty);
    a.land(end);
    mov_mi8(a.buf(), Mem::index(RBX, RAX, 0, 0), 0);
    alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
    alu_ri(a.buf(), Alu::Add, true, RSP, TEXT + 2 * ROOM);
    pop(a.buf(), RBX);
    ret(a.buf());
    a.0
}

/// fflush(rdi): writes out what waits in the stream for output. 0, or -1 with `errno`; the bytes are gone then.
fn flush() -> CompiledFn {
    let mut a = XAsm::default();
    push(a.buf(), RBX);
    a.addr(RBX, Target::Argv);
    lea(a.buf(), true, RBX, Mem::base(RBX, OUT));
    mov_rm(a.buf(), true, RSI, Mem::base(RBX, BEGIN));
    mov_rm(a.buf(), true, RDX, Mem::base(RBX, NEXT));
    alu_rr(a.buf(), Alu::Sub, true, RDX, RSI);
    alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
    test_rr(a.buf(), true, RDX, RDX);
    let empty = a.skip_jcc(Cc::E);
    mov_mr(a.buf(), true, Mem::base(RBX, NEXT), RSI);
    mov_imm32(a.buf(), false, RDI, 1);
    a.import(Import::C(CFn::Write));
    test_rr(a.buf(), true, RAX, RAX);
    mov_imm32(a.buf(), false, RAX, 0);
    let good = a.skip_jcc(Cc::NS);
    mov_mi(a.buf(), false, Mem::base(RBX, FAILED), 1);
    mov_imm32(a.buf(), false, RAX, -1);
    a.land(good);
    a.land(empty);
    pop(a.buf(), RBX);
    ret(a.buf());
    a.0
}

fn ferror() -> CompiledFn {
    let mut a = XAsm::default();
    mov_rm(a.buf(), false, RAX, Mem::base(RDI, FAILED));
    ret(a.buf());
    a.0
}

/// fwrite(rdi, 1, rdx, stdout): everything up to the last line feed goes out at once, the rest waits.
/// The result is `rdx`, or 0 with `errno`.
fn fwrite() -> CompiledFn {
    let mut a = XAsm::default();
    // With a frame, since the part at the end is called from here: see `Frames` of the linker.
    push(a.buf(), RBP);
    mov_rr(a.buf(), true, RBP, RSP);
    for r in [RBX, R12, R13, R14, R15] { push(a.buf(), r); }
    alu_ri(a.buf(), Alu::Sub, true, RSP, 8);
    mov_rr(a.buf(), true, RBX, RDI);
    mov_rr(a.buf(), true, R12, RDX);
    mov_rr(a.buf(), true, R15, RDX);
    a.addr(R13, Target::Argv);
    lea(a.buf(), true, R13, Mem::base(R13, OUT));
    // r14 = the bytes up to the last line feed
    mov_rr(a.buf(), true, R14, RDX);
    mov_imm32(a.buf(), false, RDI, 2);
    a.import(Import::C(CFn::Flock));
    let scan = a.here();
    test_rr(a.buf(), true, R14, R14);
    let no_line = a.skip_jcc(Cc::E);
    alu8_mi(a.buf(), Alu::Cmp, Mem::index(RBX, R14, 0, -1), 10);
    let line = a.skip_jcc(Cc::E);
    alu_ri(a.buf(), Alu::Sub, true, R14, 1);
    a.back_jmp(scan);
    a.land(line);
    let put_line = call_rel32(a.buf(), 0);
    test_rr(a.buf(), false, RAX, RAX);
    let failed = a.skip_jcc(Cc::S);
    a.import(Import::C(CFn::Flush));
    test_rr(a.buf(), false, RAX, RAX);
    let failed2 = a.skip_jcc(Cc::S);
    alu_rr(a.buf(), Alu::Add, true, RBX, R14);
    alu_rr(a.buf(), Alu::Sub, true, R12, R14);
    a.land(no_line);
    mov_rr(a.buf(), true, R14, R12);
    test_rr(a.buf(), true, R14, R14);
    let nothing = a.skip_jcc(Cc::E);
    let put_rest = call_rel32(a.buf(), 0);
    test_rr(a.buf(), false, RAX, RAX);
    let failed3 = a.skip_jcc(Cc::S);
    a.land(nothing);
    mov_rr(a.buf(), true, RAX, R15);
    let out = a.here();
    mov_rr(a.buf(), true, R15, RAX);
    mov_imm32(a.buf(), false, RDI, 2);
    a.import(Import::C(CFn::Funlock));
    mov_rr(a.buf(), true, RAX, R15);
    alu_ri(a.buf(), Alu::Add, true, RSP, 8);
    for r in [R15, R14, R13, R12, RBX, RBP] { pop(a.buf(), r); }
    ret(a.buf());
    for at in [failed, failed2, failed3] { a.land(at); }
    alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
    a.back_jmp(out);

    // Adds the r14 bytes at rbx to the stream. eax = 0 or -1.
    let put = a.here();
    for at in [put_line, put_rest] { patch_rel32(a.buf(), at, put); }
    alu_ri(a.buf(), Alu::Sub, true, RSP, 8);
    mov_rm(a.buf(), true, RAX, Mem::base(R13, END));
    alu_rm(a.buf(), Alu::Sub, true, RAX, Mem::base(R13, NEXT));
    alu_rr(a.buf(), Alu::Cmp, true, R14, RAX);
    let fits = a.skip_jcc(Cc::BE);
    a.import(Import::C(CFn::Flush));
    test_rr(a.buf(), false, RAX, RAX);
    let failed = a.skip_jcc(Cc::S);
    alu_ri(a.buf(), Alu::Cmp, true, R14, ROOM);
    let fits_now = a.skip_jcc(Cc::BE);
    mov_imm32(a.buf(), false, RDI, 1);
    mov_rr(a.buf(), true, RSI, RBX);
    mov_rr(a.buf(), true, RDX, R14);
    a.import(Import::C(CFn::Write));
    shift_imm(a.buf(), Shift::Sar, true, RAX, 63);
    let written = a.skip_jmp();
    a.land(fits);
    a.land(fits_now);
    mov_rm(a.buf(), true, RDI, Mem::base(R13, NEXT));
    mov_rr(a.buf(), true, RSI, RBX);
    mov_rr(a.buf(), true, RDX, R14);
    a.import(Import::C(CFn::Memcpy));
    alu_mr(a.buf(), Alu::Add, true, Mem::base(R13, NEXT), R14);
    alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
    a.land(written);
    a.land(failed);
    alu_ri(a.buf(), Alu::Add, true, RSP, 8);
    ret(a.buf());
    a.0
}

/// fgetc(stdin): a byte, or -1 at the end of the input and on errors. A console gives UTF-16.
fn fgetc() -> CompiledFn {
    const COUNT: i32 = 64;
    const CONTROL: i32 = 72;
    let mut a = XAsm::default();
    push(a.buf(), RBX);
    push(a.buf(), R12);
    push(a.buf(), R13);
    alu_ri(a.buf(), Alu::Sub, true, RSP, 112);
    a.addr(RBX, Target::Argv);
    mov_rm(a.buf(), true, RAX, Mem::base(RBX, IN + AT));
    alu_rm(a.buf(), Alu::Cmp, true, RAX, Mem::base(RBX, IN + STOP));
    let there = a.skip_jcc(Cc::NE);
    mov_mi(a.buf(), true, Mem::base(RSP, COUNT), 0);
    mov_imm32(a.buf(), false, RCX, -10);
    let absent = standard(&mut a);
    mov_rr(a.buf(), true, R12, RAX);
    mov_rr(a.buf(), true, RCX, RAX);
    lea(a.buf(), true, RDX, Mem::base(RSP, CONTROL));
    call(&mut a, kernel("GetConsoleMode"));
    test_rr(a.buf(), false, RAX, RAX);
    let console = a.skip_jcc(Cc::NE);
    mov_rr(a.buf(), true, RCX, R12);
    lea(a.buf(), true, RDX, Mem::base(RBX, INPUT));
    mov_imm32(a.buf(), false, R8, INPUT_ROOM);
    lea(a.buf(), true, R9, Mem::base(RSP, COUNT));
    mov_mi(a.buf(), true, Mem::base(RSP, 32), 0);
    call(&mut a, kernel("ReadFile"));
    test_rr(a.buf(), false, RAX, RAX);
    let read = a.skip_jcc(Cc::NE);
    call(&mut a, kernel("GetLastError"));
    alu_ri(a.buf(), Alu::Cmp, false, RAX, BROKEN_PIPE);
    let end = a.skip_jcc(Cc::E);
    alu_ri(a.buf(), Alu::Cmp, false, RAX, INVALID_HANDLE);
    let end2 = a.skip_jcc(Cc::E);
    let failed = a.here();
    mov_mi(a.buf(), false, Mem::base(RBX, IN + FAILED), 1);
    let give = a.skip_jmp();

    // Ctrl-Z ends the input at once, as in Rust.
    a.land(console);
    mov_mi(a.buf(), false, Mem::base(RSP, CONTROL), 16);
    mov_mi(a.buf(), false, Mem::base(RSP, CONTROL + 4), 0);
    mov_mi(a.buf(), false, Mem::base(RSP, CONTROL + 8), 1 << 26);
    mov_mi(a.buf(), false, Mem::base(RSP, CONTROL + 12), 0);
    // r13 = 1 if the last time left half a character, which goes before what comes now
    movzx_rm16(a.buf(), R13, Mem::base(RBX, HALF));
    mov_mr16(a.buf(), Mem::base(RBX, WIDE), R13);
    mov_mi(a.buf(), false, Mem::base(RBX, HALF), 0);
    test_rr(a.buf(), false, R13, R13);
    let none = a.skip_jcc(Cc::E);
    mov_imm32(a.buf(), false, R13, 1);
    a.land(none);
    let again = a.here();
    alu_rr(a.buf(), Alu::Xor, false, RCX, RCX);
    call(&mut a, kernel("SetLastError"));
    mov_rr(a.buf(), true, RCX, R12);
    lea(a.buf(), true, RDX, Mem::index(RBX, R13, 1, WIDE));
    mov_imm32(a.buf(), false, R8, READ_ROOM);
    alu_rr(a.buf(), Alu::Sub, false, R8, R13);
    lea(a.buf(), true, R9, Mem::base(RSP, COUNT));
    lea(a.buf(), true, RAX, Mem::base(RSP, CONTROL));
    mov_mr(a.buf(), true, Mem::base(RSP, 32), RAX);
    call(&mut a, kernel("ReadConsoleW"));
    test_rr(a.buf(), false, RAX, RAX);
    a.back_jcc(Cc::E, failed);
    mov_rm(a.buf(), false, R9, Mem::base(RSP, COUNT));
    test_rr(a.buf(), false, R9, R9);
    let some = a.skip_jcc(Cc::NE);
    // Somebody pressed Ctrl-C, and we are still here.
    call(&mut a, kernel("GetLastError"));
    alu_ri(a.buf(), Alu::Cmp, false, RAX, OPERATION_ABORTED);
    a.back_jcc(Cc::E, again);
    alu_rr(a.buf(), Alu::Xor, false, R9, R9);
    let counted = a.skip_jmp();
    a.land(some);
    lea(a.buf(), true, RAX, Mem::index(RBX, R13, 1, WIDE));
    alu16_mi8(a.buf(), Alu::Cmp, Mem::index(RAX, R9, 1, -2), 26);
    let whole = a.skip_jcc(Cc::NE);
    alu_ri(a.buf(), Alu::Sub, false, R9, 1);
    a.land(whole);
    a.land(counted);
    alu_rr(a.buf(), Alu::Add, false, R9, R13);
    let end3 = a.skip_jcc(Cc::E);
    movzx_rm16(a.buf(), RAX, Mem::index(RBX, R9, 1, WIDE - 2));
    mov_rr(a.buf(), false, RCX, RAX);
    alu_ri(a.buf(), Alu::And, false, RCX, 0xFC00);
    alu_ri(a.buf(), Alu::Cmp, false, RCX, 0xD800);
    let whole = a.skip_jcc(Cc::NE);
    mov_mr(a.buf(), false, Mem::base(RBX, HALF), RAX);
    alu_ri(a.buf(), Alu::Sub, false, R9, 1);
    let end4 = a.skip_jcc(Cc::E);
    a.land(whole);
    mov_imm32(a.buf(), false, RCX, UTF8);
    mov_imm32(a.buf(), false, RDX, 0x80); // WC_ERR_INVALID_CHARS
    lea(a.buf(), true, R8, Mem::base(RBX, WIDE));
    lea(a.buf(), true, RAX, Mem::base(RBX, INPUT));
    mov_mr(a.buf(), true, Mem::base(RSP, 32), RAX);
    mov_mi(a.buf(), true, Mem::base(RSP, 40), INPUT_ROOM);
    mov_mi(a.buf(), true, Mem::base(RSP, 48), 0);
    mov_mi(a.buf(), true, Mem::base(RSP, 56), 0);
    call(&mut a, kernel("WideCharToMultiByte"));
    mov_mr(a.buf(), false, Mem::base(RSP, COUNT), RAX);
    test_rr(a.buf(), false, RAX, RAX);
    a.back_jcc(Cc::E, failed);

    a.land(read);
    mov_rm(a.buf(), false, RCX, Mem::base(RSP, COUNT));
    test_rr(a.buf(), false, RCX, RCX);
    let end5 = a.skip_jcc(Cc::E);
    lea(a.buf(), true, RAX, Mem::base(RBX, INPUT));
    alu_rr(a.buf(), Alu::Add, true, RCX, RAX);
    mov_mr(a.buf(), true, Mem::base(RBX, IN + STOP), RCX);
    a.land(there);
    lea(a.buf(), true, RCX, Mem::base(RAX, 1));
    mov_mr(a.buf(), true, Mem::base(RBX, IN + AT), RCX);
    movzx_rm8(a.buf(), RAX, Mem::base(RAX, 0));
    let out = a.here();
    alu_ri(a.buf(), Alu::Add, true, RSP, 112);
    pop(a.buf(), R13);
    pop(a.buf(), R12);
    pop(a.buf(), RBX);
    ret(a.buf());
    for at in [absent, end, end2, end3, end4, end5] { a.land(at); }
    mov_mi(a.buf(), false, Mem::base(RBX, IN + FAILED), 0);
    a.land(give);
    mov_imm32(a.buf(), false, RAX, -1);
    a.back_jmp(out);
    a.0
}

/// ungetc(edi, stdin) of the byte that `fgetc` has just given.
fn ungetc() -> CompiledFn {
    let mut a = XAsm::default();
    a.addr(RAX, Target::Argv);
    alu_mi(a.buf(), Alu::Sub, true, Mem::base(RAX, IN + AT), 1);
    mov_rr(a.buf(), false, RAX, RDI);
    ret(a.buf());
    a.0
}

/// getline(rdi: &mut block, rsi: &mut its size, stdin): the length, or -1.
fn getline() -> CompiledFn {
    const STREAM: u8 = R13;
    const LEN: u8 = R14;
    const PART: u8 = R15;
    let mut a = XAsm::default();
    for r in [RBX, R12, R13, R14, R15] { push(a.buf(), r); }
    alu_ri(a.buf(), Alu::Sub, true, RSP, 16);
    mov_rr(a.buf(), true, RBX, RDI);
    mov_rr(a.buf(), true, R12, RSI);
    a.addr(STREAM, Target::Argv);
    lea(a.buf(), true, STREAM, Mem::base(STREAM, IN));
    alu_rr(a.buf(), Alu::Xor, false, LEN, LEN);
    let again = a.here();
    mov_rm(a.buf(), true, RCX, Mem::base(STREAM, AT));
    alu_rm(a.buf(), Alu::Cmp, true, RCX, Mem::base(STREAM, STOP));
    let there = a.skip_jcc(Cc::NE);
    a.import(Import::C(CFn::Fgetc));
    test_rr(a.buf(), false, RAX, RAX);
    let end = a.skip_jcc(Cc::S);
    alu_mi(a.buf(), Alu::Sub, true, Mem::base(STREAM, AT), 1);
    mov_rm(a.buf(), true, RCX, Mem::base(STREAM, AT));
    a.land(there);
    // PART = bytes up to the line feed, or all; [rsp] = 1 if there is one
    mov_rm(a.buf(), true, RDX, Mem::base(STREAM, STOP));
    mov_mi(a.buf(), true, Mem::base(RSP, 0), 0);
    mov_rr(a.buf(), true, PART, RCX);
    let scan = a.here();
    alu_ri(a.buf(), Alu::Add, true, PART, 1);
    alu8_mi(a.buf(), Alu::Cmp, Mem::base(PART, -1), 10);
    let line = a.skip_jcc(Cc::E);
    alu_rr(a.buf(), Alu::Cmp, true, PART, RDX);
    a.back_jcc(Cc::NE, scan);
    let whole = a.skip_jmp();
    a.land(line);
    mov_mi(a.buf(), true, Mem::base(RSP, 0), 1);
    a.land(whole);
    alu_rr(a.buf(), Alu::Sub, true, PART, RCX);
    lea(a.buf(), true, RAX, Mem::index(LEN, PART, 0, 1));
    alu_rm(a.buf(), Alu::Cmp, true, RAX, Mem::base(R12, 0));
    let room = a.skip_jcc(Cc::BE);
    lea(a.buf(), true, RSI, Mem::index(RAX, RAX, 0, 128));
    mov_mr(a.buf(), true, Mem::base(RSP, 8), RSI);
    mov_rm(a.buf(), true, RDI, Mem::base(RBX, 0));
    a.import(Import::C(CFn::Realloc));
    test_rr(a.buf(), true, RAX, RAX);
    let none = a.skip_jcc(Cc::E);
    mov_mr(a.buf(), true, Mem::base(RBX, 0), RAX);
    mov_rm(a.buf(), true, RSI, Mem::base(RSP, 8));
    mov_mr(a.buf(), true, Mem::base(R12, 0), RSI);
    a.land(room);
    mov_rm(a.buf(), true, RDI, Mem::base(RBX, 0));
    alu_rr(a.buf(), Alu::Add, true, RDI, LEN);
    mov_rm(a.buf(), true, RSI, Mem::base(STREAM, AT));
    mov_rr(a.buf(), true, RDX, PART);
    a.import(Import::C(CFn::Memcpy));
    alu_mr(a.buf(), Alu::Add, true, Mem::base(STREAM, AT), PART);
    alu_rr(a.buf(), Alu::Add, true, LEN, PART);
    alu_mi(a.buf(), Alu::Cmp, true, Mem::base(RSP, 0), 0);
    a.back_jcc(Cc::E, again);
    let finish = a.here();
    mov_rm(a.buf(), true, RCX, Mem::base(RBX, 0));
    mov_mi8(a.buf(), Mem::index(RCX, LEN, 0, 0), 0);
    let out = a.here();
    mov_rr(a.buf(), true, RAX, LEN);
    alu_ri(a.buf(), Alu::Add, true, RSP, 16);
    for r in [R15, R14, R13, R12, RBX] { pop(a.buf(), r); }
    ret(a.buf());
    // The last line may lack its line feed.
    a.land(end);
    alu_mi(a.buf(), Alu::Cmp, false, Mem::base(STREAM, FAILED), 0);
    let failed = a.skip_jcc(Cc::NE);
    test_rr(a.buf(), true, LEN, LEN);
    a.back_jcc(Cc::NE, finish);
    a.land(failed);
    a.land(none);
    mov_imm32(a.buf(), true, LEN, -1);
    a.back_jmp(out);
    a.0
}

/// clock_gettime(edi, rsi): 0 is the time of the day, everything else a clock that never goes back.
fn clock_gettime() -> CompiledFn {
    let mut a = XAsm::default();
    push(a.buf(), RBX);
    alu_ri(a.buf(), Alu::Sub, true, RSP, 48);
    mov_rr(a.buf(), true, RBX, RSI);
    lea(a.buf(), true, RCX, Mem::base(RSP, 32));
    test_rr(a.buf(), false, RDI, RDI);
    let steady = a.skip_jcc(Cc::NE);
    call(&mut a, kernel("GetSystemTimePreciseAsFileTime"));
    mov_rm(a.buf(), true, RAX, Mem::base(RSP, 32));
    // From 1601 to 1970 in steps of 100 ns
    mov_imm64(a.buf(), RCX, 116_444_736_000_000_000);
    alu_rr(a.buf(), Alu::Sub, true, RAX, RCX);
    mov_imm32(a.buf(), false, RCX, 10_000_000);
    let split = a.skip_jmp();
    a.land(steady);
    call(&mut a, kernel("QueryPerformanceCounter"));
    lea(a.buf(), true, RCX, Mem::base(RSP, 40));
    call(&mut a, kernel("QueryPerformanceFrequency"));
    mov_rm(a.buf(), true, RAX, Mem::base(RSP, 32));
    mov_rm(a.buf(), true, RCX, Mem::base(RSP, 40));
    a.land(split);
    // rax counts from 0 on, rcx is the number of steps in a second
    alu_rr(a.buf(), Alu::Xor, false, RDX, RDX);
    div(a.buf(), true, RCX);
    mov_mr(a.buf(), true, Mem::base(RBX, 0), RAX);
    imul_rri(a.buf(), true, RAX, RDX, 1_000_000_000);
    alu_rr(a.buf(), Alu::Xor, false, RDX, RDX);
    div(a.buf(), true, RCX);
    mov_mr(a.buf(), true, Mem::base(RBX, 8), RAX);
    alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
    alu_ri(a.buf(), Alu::Add, true, RSP, 48);
    pop(a.buf(), RBX);
    ret(a.buf());
    a.0
}

/// exit(edi). As in Rust, what waits for output goes out unless another thread has the output at that moment: that one may
/// never give it back.
fn exit() -> CompiledFn {
    let mut a = XAsm::default();
    alu_ri(a.buf(), Alu::Sub, true, RSP, 40);
    mov_mr(a.buf(), false, Mem::base(RSP, 32), RDI);
    a.addr(RAX, Target::Argv);
    mov_rm(a.buf(), true, RAX, Mem::base(RAX, TLS_EXIT));
    test_rr(a.buf(), true, RAX, RAX);
    let empty = a.skip_jcc(Cc::E);
    call_reg(a.buf(), RAX);
    a.land(empty);
    // The first thread that comes here ends the program. Another one must not do so while the first still writes.
    a.addr(RCX, Target::Argv);
    alu_ri(a.buf(), Alu::Add, true, RCX, LOCK_EXIT);
    call(&mut a, kernel("EnterCriticalSection"));
    a.addr(RCX, Target::Argv);
    alu_ri(a.buf(), Alu::Add, true, RCX, LOCK_OUT);
    call(&mut a, kernel("TryEnterCriticalSection"));
    test_rr(a.buf(), false, RAX, RAX);
    let taken = a.skip_jcc(Cc::E);
    a.import(Import::C(CFn::Flush));
    a.land(taken);
    mov_rm(a.buf(), false, RCX, Mem::base(RSP, 32));
    call(&mut a, kernel("ExitProcess"));
    ud2(a.buf());
    a.0
}

/// As `std::process::abort` of Rust: nothing is written out, the code is 0xC0000409.
pub(super) fn abort() -> CompiledFn {
    let mut a = XAsm::default();
    mov_imm32(a.buf(), false, RCX, 7); // FAST_FAIL_FATAL_APP_EXIT
    a.buf().extend_from_slice(&[0xCD, 0x29]); // int 0x29
    ud2(a.buf());
    a.0
}

/// mmap(rdi, rsi, ..) of memory without a file: at `rdi` if that is free, else elsewhere. -1 if there is none.
fn mmap() -> CompiledFn {
    let mut a = XAsm::default();
    push(a.buf(), RBX);
    alu_ri(a.buf(), Alu::Sub, true, RSP, 32);
    mov_rr(a.buf(), true, RBX, RSI);
    let again = a.here();
    mov_rr(a.buf(), true, RCX, RDI);
    mov_rr(a.buf(), true, RDX, RBX);
    mov_imm32(a.buf(), false, R8, 0x3000); // MEM_COMMIT | MEM_RESERVE
    mov_imm32(a.buf(), false, R9, 4); // PAGE_READWRITE
    call(&mut a, kernel("VirtualAlloc")); // keeps rdi
    test_rr(a.buf(), true, RAX, RAX);
    let got = a.skip_jcc(Cc::NE);
    test_rr(a.buf(), true, RDI, RDI);
    mov_imm32(a.buf(), true, RDI, 0);
    a.back_jcc(Cc::NE, again);
    mov_imm32(a.buf(), true, RAX, -1);
    a.land(got);
    alu_ri(a.buf(), Alu::Add, true, RSP, 32);
    pop(a.buf(), RBX);
    ret(a.buf());
    a.0
}

/// How ucrtbase.dll is to format: C99 results of `snprintf`, and rounding of what is exactly in the middle to even.
const STANDARD: i32 = 0x22;

/// `__stdio_common_vsprintf(STANDARD, rdx, r8, r9, 0, rsp + 48)`: length in `rax`, negative on errors.
fn vsprintf(a: &mut XAsm) {
    mov_imm32(a.buf(), false, RCX, STANDARD);
    mov_mi(a.buf(), true, Mem::base(RSP, 32), 0); // locale
    lea(a.buf(), true, RAX, Mem::base(RSP, 48));
    mov_mr(a.buf(), true, Mem::base(RSP, 40), RAX);
    call(a, ucrt("__stdio_common_vsprintf"));
    movsxd_rr(a.buf(), RAX, RAX);
}

/// snprintf(rdi, rsi, rdx, ecx, xmm0), which is all that the runtime asks for.
fn snprintf() -> CompiledFn {
    let mut a = XAsm::default();
    alu_ri(a.buf(), Alu::Sub, true, RSP, 72);
    mov_mr(a.buf(), true, Mem::base(RSP, 48), RCX);
    movsd_mr(a.buf(), Mem::base(RSP, 56), XMM0);
    mov_rr(a.buf(), true, R9, RDX);
    mov_rr(a.buf(), true, R8, RSI);
    mov_rr(a.buf(), true, RDX, RDI);
    vsprintf(&mut a);
    alu_ri(a.buf(), Alu::Add, true, RSP, 72);
    ret(a.buf());
    a.0
}

/// printf(rdi, ..), or dprintf(edi, rsi, ..): the length, or -1 with `errno`. Whole numbers and addresses
/// follow, or one f64 if `al` is not 0.
fn print(to_file: bool) -> CompiledFn {
    const TEXT: i32 = 48 + 8 * MOST as i32;
    const SIZE: i32 = 1024;
    const BLOCK: i32 = TEXT + SIZE;
    const FILE: i32 = BLOCK + 8;
    const FRAME: i32 = FILE + 8;
    const MOST: usize = 10;
    const _: () = assert!(FRAME % 16 == 0);
    let mut a = XAsm::default();
    push(a.buf(), RBP);
    mov_rr(a.buf(), true, RBP, RSP);
    push(a.buf(), RBX);
    push(a.buf(), R12);
    alu_ri(a.buf(), Alu::Sub, true, RSP, FRAME);
    mov_mr(a.buf(), true, Mem::base(RSP, FILE), RDI);
    let first = if to_file { 2 } else { 1 };
    mov_rr(a.buf(), true, RBX, INTS[first - 1]);
    test8_rr(a.buf(), RAX, RAX);
    let float = a.skip_jcc(Cc::NE);
    let registers = 6 - first;
    for k in 0..MOST {
        let r = if k < registers { INTS[first + k] } else {
            mov_rm(a.buf(), true, RAX, Mem::base(RBP, 16 + 8 * (k - registers) as i32));
            RAX
        };
        mov_mr(a.buf(), true, Mem::base(RSP, 48 + 8 * k as i32), r);
    }
    let ready = a.skip_jmp();
    a.land(float);
    movsd_mr(a.buf(), Mem::base(RSP, 48), XMM0);
    a.land(ready);

    alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
    mov_mr(a.buf(), true, Mem::base(RSP, BLOCK), RAX);
    lea(a.buf(), true, RDX, Mem::base(RSP, TEXT));
    mov_imm32(a.buf(), false, R8, SIZE);
    mov_rr(a.buf(), true, R9, RBX);
    vsprintf(&mut a);
    mov_rr(a.buf(), true, R12, RAX);
    test_rr(a.buf(), true, R12, R12);
    let failed = a.skip_jcc(Cc::S);
    lea(a.buf(), true, RSI, Mem::base(RSP, TEXT));
    alu_ri(a.buf(), Alu::Cmp, true, R12, SIZE);
    let short = a.skip_jcc(Cc::B);
    // Once more, into a block that is large enough.
    lea(a.buf(), true, RCX, Mem::base(R12, 1));
    call(&mut a, ucrt("malloc"));
    test_rr(a.buf(), true, RAX, RAX);
    let failed2 = a.skip_jcc(Cc::E);
    mov_mr(a.buf(), true, Mem::base(RSP, BLOCK), RAX);
    mov_rr(a.buf(), true, RDX, RAX);
    lea(a.buf(), true, R8, Mem::base(R12, 1));
    mov_rr(a.buf(), true, R9, RBX);
    vsprintf(&mut a);
    mov_rm(a.buf(), true, RSI, Mem::base(RSP, BLOCK));
    a.land(short);
    mov_rr(a.buf(), true, RDX, R12);
    if to_file {
        mov_rm(a.buf(), false, RDI, Mem::base(RSP, FILE));
        a.import(Import::C(CFn::Write));
    } else {
        mov_rr(a.buf(), true, RDI, RSI);
        mov_imm32(a.buf(), false, RSI, 1);
        a.import(Import::C(CFn::Fwrite));
    }
    alu_rr(a.buf(), Alu::Cmp, true, RAX, R12);
    let failed3 = a.skip_jcc(Cc::NE);
    mov_rm(a.buf(), true, RCX, Mem::base(RSP, BLOCK));
    call(&mut a, ucrt("free"));
    let done = a.skip_jmp();
    for at in [failed, failed2, failed3] { a.land(at); }
    mov_imm32(a.buf(), true, R12, -1);
    a.land(done);
    mov_rr(a.buf(), true, RAX, R12);
    alu_ri(a.buf(), Alu::Add, true, RSP, FRAME);
    pop(a.buf(), R12);
    pop(a.buf(), RBX);
    pop(a.buf(), RBP);
    ret(a.buf());
    a.0
}

/// Where Windows starts the program, with the stack as after a call.
pub(super) fn start() -> CompiledFn {
    let mut a = XAsm::default();
    push(a.buf(), RBP);
    mov_rr(a.buf(), true, RBP, RSP);
    alu_ri(a.buf(), Alu::Sub, true, RSP, 48);
    // As in Rust: room to tell that the stack is full, which takes more than Windows keeps when a processor has many registers.
    mov_mi(a.buf(), false, Mem::base(RSP, 40), 0x5000);
    lea(a.buf(), true, RCX, Mem::base(RSP, 40));
    call(&mut a, kernel("SetThreadStackGuarantee"));
    a.addr(RCX, Target::Argv);
    lea(a.buf(), true, RAX, Mem::base(RCX, IN));
    mov_mr(a.buf(), true, Mem::base(RCX, STDIN), RAX);
    lea(a.buf(), true, RAX, Mem::base(RCX, OUT));
    mov_mr(a.buf(), true, Mem::base(RCX, STDOUT), RAX);
    lea(a.buf(), true, RAX, Mem::base(RCX, BUFFER));
    for field in [BEGIN, NEXT, FIRST] { mov_mr(a.buf(), true, Mem::base(RCX, OUT + field), RAX); }
    lea(a.buf(), true, RAX, Mem::base(RCX, BUFFER + ROOM));
    mov_mr(a.buf(), true, Mem::base(RCX, OUT + END), RAX);
    mov_mi(a.buf(), true, Mem::base(RCX, STDERR), 3);
    for i in 0..4 {
        a.addr(RCX, Target::Argv);
        alu_ri(a.buf(), Alu::Add, true, RCX, LOCKS + LOCK * i);
        call(&mut a, kernel("InitializeCriticalSection"));
    }
    a.call(Target::Main);
    alu_rr(a.buf(), Alu::Xor, false, RDI, RDI);
    a.import(Import::Exit);
    ud2(a.buf());
    a.0
}
