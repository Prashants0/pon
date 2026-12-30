//! x86-64 routines of `pon_ir::Runtime` (System V AMD64 ABI).
//!
//! Conventions between `x64::gen` and `x64::runtime`:
//! - `Panic`: `rdi` = trap number (< 16) or NUL-terminated message pointer;
//!   `esi` = `Pos::line`; `edx` = `Pos::col` (0 = library, `u32::MAX` = caller, bit 31 = absolute);
//!   `rcx` = `&fn_line` (`Target::FnLine` / `Target::FnLineOf`).
//! - `PanicBounds`: `rdi` = index, `esi` = line, `edx` = col, `rcx` = `&fn_line`, `r8` = len.
//! - `PanicBytes`: `esi` = line, `edx` = col, `rcx` = `&fn_line`, `r8` = addr, `r9` = len.
//! - `PrintBytes`: `rdi` = ptr, `rsi` = len (clobbers caller-saved regs).
//! - `PrintF64` / `PrintF32`: `xmm0` = value.
//! - `FormatInt`: `rdi` = buf, `rsi` = val, `edx` = mode -> length in `rax`.
//! - `FormatF64`: `rdi` = buf, `edx` = mode, `xmm0` = val -> length in `rax`.
//! - `FindSite`: `r10` = return PC -> `r11` = image base, `r8d` = landing pad (0x7fffffff if none),
//!   `eax` = line, `edx` = col. Touches only `rax, rcx, rdx, r8, r9, r10, r11`.
//! - `FindCaller`: `r10` = return PC, `r11` = caller's `rbp` -> `esi` = line, `edx` = col (with bit 31 set if nonzero).
use crate::runtime::pow10_table;
use crate::x64::enc::*;
use crate::x64::win;
use crate::{FORMAT_F32, FORMAT_F64, FORMAT_FIXED, FORMAT_I32, FORMAT_UNSIGNED, TRAP_MESSAGES, END_OF_REPORT};
use pon_ir::*;
use std::sync::Arc;

pub const FORMAT_ROOM: u32 = 352;

pub fn all_for(platform: Platform, report: Option<u32>) -> Vec<(Runtime, CompiledFn)> {
    let linux = platform.os() == Os::Linux;
    let windows = platform.os() == Os::Windows;
    let mut all = vec![
        (Runtime::Start, if windows { win::start() } else { start(linux) }),
        (Runtime::Panic, panic(linux, report)),
        (Runtime::PanicBounds, panic_bounds(linux, report)),
        (Runtime::PrintBytes, print_bytes()),
        (Runtime::PrintError, print_error()),
        (Runtime::Abort, if windows { win::abort() } else { abort() }),
        (Runtime::PrintF64, print_float(FORMAT_F64)),
        (Runtime::PrintF32, print_float(FORMAT_F32)),
        (Runtime::PanicBytes, panic_bytes(linux, report)),
        (Runtime::FormatF64, format()),
        (Runtime::FormatInt, format_int()),
        (Runtime::FindSite, find_site()),
        (Runtime::FindCaller, find_caller()),
    ];
    if !windows {
        all.insert(1, (Runtime::StartIo, start_io(linux)));
    }
    if cleanup() {
        all.extend([(Runtime::Unwind, unwind()), (Runtime::Block, block()), (Runtime::Attempt, attempt())]);
    }
    if threads() { all.push((Runtime::End, if windows { hand_over() } else { end() })) }
    all
}

pub(crate) struct XAsm(pub(crate) CompiledFn);

impl Default for XAsm {
    fn default() -> Self {
        Self(CompiledFn { code: Code::X64(Vec::new()), ..CompiledFn::default() })
    }
}

impl XAsm {
    #[inline]
    pub(crate) fn buf(&mut self) -> &mut Vec<u8> { self.0.code.x64_mut() }
    /// The beginning of a frame that does not stand from the first instruction to the last.
    pub(crate) fn enter(&mut self) {
        let at = self.here() as u32;
        self.0.frames.push((at, u32::MAX));
        push(self.buf(), RBP);
        mov_rr(self.buf(), true, RBP, RSP);
    }
    /// What follows runs without it.
    pub(crate) fn left(&mut self) { let at = self.here() as u32; self.0.frames.last_mut().unwrap().1 = at }
    #[inline]
    pub(crate) fn here(&self) -> usize { self.0.code.x64().len() }

    pub(crate) fn call(&mut self, target: Target) {
        let at = call_rel32(self.buf(), 0);
        self.0.relocs.push(Reloc { at: at as u32, kind: RelocKind::Disp32, target });
    }
    pub(crate) fn jmp(&mut self, target: Target) {
        let at = jmp_rel32(self.buf(), 0);
        self.0.relocs.push(Reloc { at: at as u32, kind: RelocKind::Disp32, target });
    }
    pub(crate) fn import(&mut self, i: Import) { self.call(Target::Import(i)); }
    pub(crate) fn addr(&mut self, dst: u8, target: Target) {
        lea(self.buf(), true, dst, Mem::rip(0));
        let at = self.here() - 4;
        self.0.relocs.push(Reloc { at: at as u32, kind: RelocKind::RipRel32, target });
    }
    pub(crate) fn text(&mut self, dst: u8, s: &str) {
        self.0.strs.push(s.as_bytes().to_vec());
        let idx = self.0.strs.len() as u32 - 1;
        self.addr(dst, Target::Str(idx));
    }
    pub(crate) fn table(&mut self, dst: u8, bytes: Vec<u8>) {
        self.0.tables.push(Arc::new(Table { writable: vec![], bytes, links: vec![], funcs: vec![] }));
        let idx = self.0.tables.len() as u32 - 1;
        self.addr(dst, Target::Table(idx));
    }
    pub(crate) fn skip_jmp(&mut self) -> usize { jmp_rel32(self.buf(), 0) }
    pub(crate) fn skip_jcc(&mut self, cc: Cc) -> usize { jcc_rel32(self.buf(), cc, 0) }
    pub(crate) fn land(&mut self, at: usize) {
        let target = self.here();
        patch_rel32(self.buf(), at, target);
    }
    pub(crate) fn back_jmp(&mut self, to: usize) {
        let at = jmp_rel32(self.buf(), 0);
        patch_rel32(self.buf(), at, to);
    }
    pub(crate) fn back_jcc(&mut self, cc: Cc, to: usize) {
        let at = jcc_rel32(self.buf(), cc, 0);
        patch_rel32(self.buf(), at, to);
    }
}

fn start_io(linux: bool) -> CompiledFn {
    let mut a = XAsm::default();
    push(a.buf(), RBP);
    mov_rr(a.buf(), true, RBP, RSP);
    alu_ri(a.buf(), Alu::Sub, true, RSP, 16);
    if linux {
        // Preserve `argv` (`rsi`) across C calls for `Start`.
        mov_mr(a.buf(), true, Mem::base(RBP, -8), RSI);
    }
    for fd in 0..3i32 {
        // fcntl(fd, F_GETFD=1, 0)
        mov_imm32(a.buf(), false, RDI, fd);
        mov_imm32(a.buf(), false, RSI, 1);
        alu_rr(a.buf(), Alu::Xor, false, RDX, RDX);
        alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
        a.import(Import::C(CFn::Fcntl));
        test_rr(a.buf(), false, RAX, RAX);
        let present = a.skip_jcc(Cc::NS);
        a.text(RDI, "/dev/null");
        mov_imm32(a.buf(), false, RSI, 2); // O_RDWR
        alu_rr(a.buf(), Alu::Xor, false, RDX, RDX);
        alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
        a.import(Import::C(CFn::Open));
        alu_ri(a.buf(), Alu::Cmp, false, RAX, fd);
        let filled = a.skip_jcc(Cc::E);
        mov_imm32(a.buf(), false, RDI, 126);
        a.import(Import::Exit);
        ud2(a.buf());
        a.land(filled);
        a.land(present);
    }
    // Match Rust's 8 KiB stdin read-ahead buffer.
    if linux {
        mov_imm32(a.buf(), false, RDI, 8192);
        a.import(Import::C(CFn::Malloc));
        mov_mr(a.buf(), true, Mem::base(RBP, -16), RAX);
        a.import(Import::C(CFn::Stdin));
        mov_rm(a.buf(), true, RDI, Mem::base(RAX, 0));
        mov_rm(a.buf(), true, RSI, Mem::base(RBP, -16));
        alu_rr(a.buf(), Alu::Xor, false, RDX, RDX); // _IOFBF
        mov_imm32(a.buf(), false, RCX, 8192);
        a.import(Import::Setvbuf);
        mov_rm(a.buf(), true, RSI, Mem::base(RBP, -8));
    } else {
        a.import(Import::C(CFn::Stdin));
        mov_rm(a.buf(), true, RDI, Mem::base(RAX, 0));
        alu_rr(a.buf(), Alu::Xor, false, RSI, RSI);
        alu_rr(a.buf(), Alu::Xor, false, RDX, RDX);
        mov_imm32(a.buf(), false, RCX, 8192);
        a.import(Import::Setvbuf);
    }
    alu_ri(a.buf(), Alu::Add, true, RSP, 16);
    pop(a.buf(), RBP);
    a.jmp(Target::Runtime(Runtime::Start));
    a.0
}

fn start(linux: bool) -> CompiledFn {
    let mut a = XAsm::default();
    push(a.buf(), RBP);
    mov_rr(a.buf(), true, RBP, RSP);
    if linux {
        // Save `argv` (`rsi` from `__libc_start_main` or `Image`) into `Target::Argv`.
        a.addr(RAX, Target::Argv);
        mov_mr(a.buf(), true, Mem::base(RAX, 0), RSI);
    }
    // signal(SIGPIPE=13, SIG_IGN=1)
    mov_imm32(a.buf(), false, RDI, 13);
    mov_imm32(a.buf(), false, RSI, 1);
    a.import(Import::C(CFn::Signal));
    // setvbuf(stdout, NULL, _IOLBF=1, 0)
    a.import(Import::C(CFn::Stdout));
    mov_rm(a.buf(), true, RDI, Mem::base(RAX, 0));
    alu_rr(a.buf(), Alu::Xor, false, RSI, RSI);
    mov_imm32(a.buf(), false, RDX, 1);
    alu_rr(a.buf(), Alu::Xor, false, RCX, RCX);
    a.import(Import::Setvbuf);
    a.call(Target::Main);
    if threads() {
        alu_rr(a.buf(), Alu::Xor, false, RDI, RDI);
        a.jmp(Target::Runtime(Runtime::End));
        return a.0
    }
    alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
    pop(a.buf(), RBP);
    ret(a.buf());
    a.0
}

/// See `Runtime::End` and the one for ARM64.
fn end() -> CompiledFn {
    let mut a = XAsm::default();
    push(a.buf(), RBP);
    mov_rr(a.buf(), true, RBP, RSP);
    alu_ri(a.buf(), Alu::And, true, RSP, -16);
    mov_rr(a.buf(), true, RBX, RDI);
    a.addr(R13, Target::Panicking);
    mov_rm(a.buf(), true, R11, Mem::base(R13, 56));
    test_rr(a.buf(), true, R11, R11);
    let none = a.skip_jcc(Cc::E);
    call_reg(a.buf(), R11);
    a.land(none);
    lea(a.buf(), true, RDI, Mem::base(R13, 72));
    alu_rr(a.buf(), Alu::Xor, false, RSI, RSI);
    mov_imm32(a.buf(), false, RDX, 1);
    super::atomic::emit(a.buf(), AtomicOp::CompareExchange, Ty::Usize, 4, 4);
    test_rr(a.buf(), true, RAX, RAX);
    let first = a.skip_jcc(Cc::E);
    let wait = a.here();
    alu_rr(a.buf(), Alu::Xor, false, RDI, RDI);
    alu_rr(a.buf(), Alu::Xor, false, RSI, RSI);
    mov_imm32(a.buf(), false, RDX, -1);
    a.import(Import::C(CFn::Poll));
    a.back_jmp(wait);
    a.land(first);
    a.import(Import::C(CFn::Stdout));
    mov_rm(a.buf(), true, R12, Mem::base(RAX, 0));
    mov_rr(a.buf(), true, RDI, R12);
    a.import(Import::C(CFn::TryLock));
    test_rr(a.buf(), false, RAX, RAX);
    let taken = a.skip_jcc(Cc::NE);
    mov_rr(a.buf(), true, RDI, R12);
    a.import(Import::C(CFn::Flush));
    a.land(taken);
    mov_rr(a.buf(), true, RDI, RBX);
    a.import(Import::C(CFn::RawExit));
    ud2(a.buf());
    a.0
}

/// `Runtime::End` on Windows, where `exit` itself does what is needed.
fn hand_over() -> CompiledFn {
    let mut a = XAsm::default();
    a.jmp(Target::Import(Import::Exit));
    a.0
}

fn exit_101(a: &mut XAsm) {
    mov_imm32(a.buf(), false, RDI, 101);
    if threads() { return a.jmp(Target::Runtime(Runtime::End)) }
    a.import(Import::Exit);
    ud2(a.buf());
}

fn abort() -> CompiledFn {
    let mut a = XAsm::default();
    push(a.buf(), RBP);
    mov_rr(a.buf(), true, RBP, RSP);
    // signal(SIGABRT=6, SIG_DFL=0)
    mov_imm32(a.buf(), false, RDI, 6);
    alu_rr(a.buf(), Alu::Xor, false, RSI, RSI);
    a.import(Import::C(CFn::Signal));
    // kill(getpid(), SIGABRT): end with signal 6 without libc::abort flushing C stdout.
    a.import(Import::C(CFn::Getpid));
    mov_rr(a.buf(), false, RDI, RAX);
    mov_imm32(a.buf(), false, RSI, 6);
    a.import(Import::C(CFn::Kill));
    a.import(Import::C(CFn::Abort));
    ud2(a.buf());
    a.0
}

fn dprintf_msg(a: &mut XAsm, fd: u32, fmt: &str) {
    mov_imm32(a.buf(), false, RDI, fd as i32);
    a.text(RSI, fmt);
    alu_rr(a.buf(), Alu::Xor, false, RAX, RAX); // 0 XMM variadic args
    a.import(Import::Dprintf);
}

/// Panic frame prologue; aligns RSP to 16 bytes even if called from an unframed leaf
/// function, and saves `rbx, r12, r13, r14` when `cleanup()` is enabled.
fn panic_frame(a: &mut XAsm) {
    push(a.buf(), RBP);
    mov_rr(a.buf(), true, RBP, RSP);
    alu_ri(a.buf(), Alu::And, true, RSP, -16);
    // Saved registers, optional thread hook arguments and outgoing arguments.
    alu_ri(a.buf(), Alu::Sub, true, RSP, if threads() { 112 } else if cleanup() { 64 } else { 48 });
    if cleanup() {
        mov_mr(a.buf(), true, Mem::base(RBP, -8), RBX);
        mov_mr(a.buf(), true, Mem::base(RBP, -16), R12);
        mov_mr(a.buf(), true, Mem::base(RBP, -24), R13);
        mov_mr(a.buf(), true, Mem::base(RBP, -32), R14);
    }
}

/// From `rsi = line | (place_off << 32)`, `edx = col`, `rcx = &fn_line`, writes:
/// `rdx = file_name`, `ecx = line`, `r8d = col` without touching `rdi`, `r9`, `rbx`, `r12..r15`.
fn panic_loc(a: &mut XAsm) {
    mov_rr(a.buf(), false, R8, RDX); // r8d = col
    test_rr(a.buf(), false, R8, R8);
    let library = a.skip_jcc(Cc::E);
    let own = a.skip_jcc(Cc::NS); // bit 31 clear => rcx already holds &fn_line
    // `find_caller` found it: upper 32 bits of `rsi` hold the place offset from image base.
    a.addr(RCX, Target::UnwindTable);
    mov_rm(a.buf(), false, R10, Mem::base(RCX, 0));
    alu_rr(a.buf(), Alu::Sub, true, RCX, R10);
    mov_rr(a.buf(), true, R10, RSI);
    shift_imm(a.buf(), Shift::Shr, true, R10, 32);
    alu_rr(a.buf(), Alu::Add, true, RCX, R10);
    alu_ri(a.buf(), Alu::And, false, R8, 0x7FFF_FFFF);
    a.land(own);
    mov_rm(a.buf(), false, RDX, Mem::base(RCX, 4));
    alu_rr(a.buf(), Alu::Add, true, RDX, RCX);
    alu_rm(a.buf(), Alu::Add, false, RSI, Mem::base(RCX, 0));
    let done = a.skip_jmp();
    a.land(library);
    mov_imm32(a.buf(), false, RSI, 1);
    a.text(RDX, "library/pon");
    a.land(done);
    mov_rr(a.buf(), false, RCX, RSI); // ecx = line
}

/// Word 15 of the main block is zero until the first pthread key is made.
/// As on arm64, a thread without a value for that key is the main thread.
fn block() -> CompiledFn {
    let mut a = XAsm::default();
    a.addr(RAX, Target::Panicking);
    if threads() {
        mov_rm(a.buf(), true, RDI, Mem::base(RAX, 120));
        test_rr(a.buf(), true, RDI, RDI);
        let single = a.skip_jcc(Cc::E);
        alu_ri(a.buf(), Alu::Sub, true, RDI, 1);
        push(a.buf(), RAX);
        a.import(Import::C(CFn::KeyGet));
        pop(a.buf(), RDI);
        test_rr(a.buf(), true, RAX, RAX);
        cmovcc(a.buf(), Cc::E, true, RAX, RDI);
        a.land(single);
    }
    ret(a.buf());
    a.0
}

/// Save the outer unwinding state around a callback. An exception coming
/// back to this frame returns 1 instead of continuing up the stack.
fn attempt() -> CompiledFn {
    let mut a = XAsm::default();
    push(a.buf(), RBP);
    mov_rr(a.buf(), true, RBP, RSP);
    alu_ri(a.buf(), Alu::Sub, true, RSP, 32);
    mov_mr(a.buf(), true, Mem::base(RBP, -8), RDI);
    mov_mr(a.buf(), true, Mem::base(RBP, -16), RSI);
    a.call(Target::Runtime(Runtime::Block));
    for off in [0, 8] {
        mov_rm(a.buf(), true, RDX, Mem::base(RAX, off));
        mov_mr(a.buf(), true, Mem::base(RBP, off - 32), RDX);
    }
    mov_rm(a.buf(), true, RDI, Mem::base(RBP, -16));
    call_mem(a.buf(), Mem::base(RBP, -8));
    let pc = a.here() as u32;
    mov_imm32(a.buf(), false, RAX, 0);
    let done = a.skip_jmp();
    let pad = a.here() as u32;
    a.0.unwind.push((pc, pad));
    a.call(Target::Runtime(Runtime::Block));
    for off in [0, 8] {
        mov_rm(a.buf(), true, RDX, Mem::base(RBP, off - 32));
        mov_mr(a.buf(), true, Mem::base(RAX, off), RDX);
    }
    mov_imm32(a.buf(), false, RAX, 1);
    a.land(done);
    mov_rr(a.buf(), true, RSP, RBP);
    pop(a.buf(), RBP);
    ret(a.buf());
    a.0
}

fn panic_state(a: &mut XAsm) {
    if threads() {
        a.call(Target::Runtime(Runtime::Block));
        mov_rr(a.buf(), true, R10, RAX);
    } else { a.addr(R10, Target::Panicking); }
}

/// Print where a panic is and what `format` says of the values. Within the message of another panic Rust leaves that out.
fn print_values(a: &mut XAsm, format: &str) {
    const AT: &str = "panicked at %s:%u:%u:\n";
    if !cleanup() { return dprintf_msg(a, 2, &format!("{AT}{format}")) }
    let kept = [(-40, R8), (-56, RDX), (-64, RCX), (-72, R9)];
    if threads() { for (off, r) in kept { mov_mr(a.buf(), true, Mem::base(RBP, off), r) } }
    panic_state(a);
    mov_rm(a.buf(), true, R11, Mem::base(R10, 80));
    if threads() { for (off, r) in kept { mov_rm(a.buf(), true, r, Mem::base(RBP, off)) } }
    test_rr(a.buf(), true, R11, R11);
    let first = a.skip_jcc(Cc::E);
    dprintf_msg(a, 2, &format!("{AT}\n"));
    let done = a.skip_jmp();
    a.land(first);
    dprintf_msg(a, 2, &format!("{AT}{format}"));
    a.land(done);
}

fn begin_message(a: &mut XAsm, linux: bool) {
    if !threads() { return }
    for (off, r) in [(-40, R8), (-56, RDX), (-64, RCX), (-72, R9)] {
        mov_mr(a.buf(), true, Mem::base(RBP, off), r);
    }
    a.import(Import::C(CFn::Stderr));
    mov_rm(a.buf(), true, RDI, Mem::base(RAX, 0));
    a.import(Import::C(CFn::Flock));
    a.call(Target::Runtime(Runtime::Block));
    mov_rm(a.buf(), true, RDX, Mem::base(RAX, 80));
    test_rr(a.buf(), true, RDX, RDX);
    let inner = a.skip_jcc(Cc::NE);
    mov_rm(a.buf(), true, RDX, Mem::base(RAX, 24));
    test_rr(a.buf(), true, RDX, RDX);
    let named = a.skip_jcc(Cc::NE);
    a.addr(R10, Target::Panicking);
    a.text(RDX, "<unnamed>");
    a.text(R11, "main");
    alu_rr(a.buf(), Alu::Cmp, true, RAX, R10);
    cmovcc(a.buf(), Cc::E, true, RDX, R11);
    a.land(named);
    mov_mr(a.buf(), true, Mem::base(RBP, -80), RDX);
    if linux {
        mov_imm32(a.buf(), false, RDI, 186); // SYS_gettid
        alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
        a.import(Import::C(CFn::Syscall));
        mov_rr(a.buf(), true, RCX, RAX);
    } else {
        mov_imm32(a.buf(), false, RDI, 0);
        lea(a.buf(), true, RSI, Mem::base(RBP, -88));
        a.import(Import::C(CFn::ThreadNumber));
        mov_rm(a.buf(), true, RCX, Mem::base(RBP, -88));
    }
    mov_rm(a.buf(), true, RDX, Mem::base(RBP, -80));
    dprintf_msg(a, 2, "\nthread '%s' (%llu) ");
    a.land(inner);
    for (off, r) in [(-40, R8), (-56, RDX), (-64, RCX), (-72, R9)] {
        mov_rm(a.buf(), true, r, Mem::base(RBP, off));
    }
}

fn link_record(a: &mut XAsm) {
    a.call(Target::Runtime(Runtime::Block));
    mov_rm(a.buf(), true, RDX, Mem::base(RAX, 16));
    mov_mr(a.buf(), true, Mem::base(RBX, 0), RDX);
    mov_mr(a.buf(), true, Mem::base(RAX, 16), RBX);
}

/// The record layout and payload tags are shared with arm64 and threads.pon.
fn record(a: &mut XAsm, kind: i32) {
    if !threads() { return }
    a.import(Import::C(CFn::Stderr));
    mov_rm(a.buf(), true, RDI, Mem::base(RAX, 0));
    a.import(Import::C(CFn::Funlock));
    mov_imm32(a.buf(), false, R14, kind);
    if kind == 1 {
        mov_imm32(a.buf(), false, R14, 4);
        mov_rm(a.buf(), true, R10, Mem::base(RBP, -48));
        test_rr(a.buf(), true, R10, R10);
        let lasts = a.skip_jcc(Cc::S);
        mov_imm32(a.buf(), false, R14, 1);
        lea(a.buf(), true, RDI, Mem::base(R12, 1));
        a.import(Import::C(CFn::Malloc));
        mov_rr(a.buf(), true, RDI, RAX);
        mov_rr(a.buf(), true, RSI, RBX);
        mov_rr(a.buf(), true, RDX, R12);
        a.import(Import::C(CFn::Memcpy));
        mov_rr(a.buf(), true, RBX, RAX);
        a.land(lasts);
    }
    mov_imm32(a.buf(), false, RDI, 40);
    a.import(Import::C(CFn::Malloc));
    mov_mr(a.buf(), true, Mem::base(RAX, 8), R14);
    mov_mr(a.buf(), true, Mem::base(RAX, 16), RBX);
    mov_mr(a.buf(), true, Mem::base(RAX, 24), R12);
    mov_rm(a.buf(), true, RDX, Mem::base(RBP, -40));
    mov_mr(a.buf(), true, Mem::base(RAX, 32), RDX);
    mov_rr(a.buf(), true, RBX, RAX);
    link_record(a);
}

fn propagate(a: &mut XAsm) {
    if !cleanup() {
        return exit_101(a);
    }
    panic_state(a);
    mov_rm(a.buf(), true, R11, Mem::base(R10, 80));
    test_rr(a.buf(), true, R11, R11);
    let first = a.skip_jcc(Cc::E);
    dprintf_msg(a, 2, "thread panicked while processing panic. aborting.\n");
    a.import(Import::C(CFn::Abort));
    a.land(first);
    mov_rm(a.buf(), true, R11, Mem::base(R10, 0));
    mov_mr(a.buf(), true, Mem::base(R10, 8), R11);
    mov_mi(a.buf(), true, Mem::base(R10, 0), 1);
    mov_rm(a.buf(), true, RBX, Mem::base(RBP, -8));
    mov_rm(a.buf(), true, R12, Mem::base(RBP, -16));
    mov_rm(a.buf(), true, R13, Mem::base(RBP, -24));
    mov_rm(a.buf(), true, R14, Mem::base(RBP, -32));
    mov_rr(a.buf(), true, RSP, RBP);
    pop(a.buf(), RBP);
    // Top of stack now holds the return PC of the panicking call; jump to Unwind.
    a.jmp(Target::Runtime(Runtime::Unwind));
}

fn panic(linux: bool, report: Option<u32>) -> CompiledFn {
    let mut a = XAsm::default();
    panic_frame(&mut a);
    // Resolve message pointer in `r9` (and save in `rbx` for optional `report`).
    mov_rr(a.buf(), true, R9, RDI);
    for (n, text) in TRAP_MESSAGES.iter().enumerate() {
        a.text(R10, text);
        alu_ri(a.buf(), Alu::Cmp, true, RDI, n as i32);
        cmovcc(a.buf(), Cc::E, true, R9, R10);
    }
    mov_rr(a.buf(), true, RBX, R9);
    panic_loc(&mut a);
    begin_message(&mut a, linux);
    // dprintf(2, fmt, file=rdx, line=ecx, col=r8d, msg=r9)
    dprintf_msg(&mut a, 2, "panicked at %s:%u:%u:\n%s\n");
    if let Some(fd) = report {
        mov_rr(a.buf(), true, RDX, RBX);
        dprintf_msg(&mut a, fd, &format!("%s{END_OF_REPORT}"));
    }
    record(&mut a, 0);
    propagate(&mut a);
    a.0
}

fn panic_bounds(linux: bool, report: Option<u32>) -> CompiledFn {
    let mut a = XAsm::default();
    panic_frame(&mut a);
    // Inputs: rdi=index, esi=line, edx=col, rcx=&fn_line, r8=len
    mov_rr(a.buf(), true, RBX, R8);  // rbx = len
    mov_rr(a.buf(), true, R12, RDI); // r12 = index
    panic_loc(&mut a);
    begin_message(&mut a, linux);
    // dprintf(2, fmt, file=rdx, line=ecx, col=r8d, len=r9, index=[rsp])
    mov_rr(a.buf(), true, R9, RBX);
    mov_mr(a.buf(), true, Mem::base(RSP, 0), R12);
    print_values(&mut a, "index out of bounds: the len is %llu but the index is %llu\n");
    if let Some(fd) = report {
        mov_rr(a.buf(), true, RDX, RBX);
        mov_rr(a.buf(), true, RCX, R12);
        dprintf_msg(&mut a, fd, &format!("index out of bounds: the len is %llu but the index is %llu{END_OF_REPORT}"));
    }
    record(&mut a, 2);
    propagate(&mut a);
    a.0
}

fn panic_bytes(linux: bool, report: Option<u32>) -> CompiledFn {
    let mut a = XAsm::default();
    panic_frame(&mut a);
    // Inputs: esi=line, edx=col, rcx=&fn_line, r8=addr, r9=len
    mov_rr(a.buf(), true, RBX, R8);
    mov_rr(a.buf(), true, R12, R9);
    let resume = threads().then(|| {
        alu_ri(a.buf(), Alu::Cmp, true, R12, -1);
        a.skip_jcc(Cc::E)
    });
    if cleanup() {
        mov_mr(a.buf(), true, Mem::base(RBP, -48), R12);
        shift_imm(a.buf(), Shift::Shl, true, R12, 1);
        shift_imm(a.buf(), Shift::Shr, true, R12, 1);
    }
    panic_loc(&mut a);
    begin_message(&mut a, linux);
    dprintf_msg(&mut a, 2, "panicked at %s:%u:%u:\n");
    if cleanup() {
        // Within the message of another panic Rust shows only what was a text before.
        panic_state(&mut a);
        mov_rm(a.buf(), true, R10, Mem::base(R10, 80));
        test_rr(a.buf(), true, R10, R10);
        let first = a.skip_jcc(Cc::E);
        mov_rm(a.buf(), true, R10, Mem::base(RBP, -48));
        alu_rr(a.buf(), Alu::Xor, false, RDX, RDX);
        test_rr(a.buf(), true, R10, R10);
        cmovcc(a.buf(), Cc::NS, true, R12, RDX);
        a.land(first);
    }
    write_line(&mut a, 2, "\n");
    if let Some(fd) = report { write_line(&mut a, fd, END_OF_REPORT) }
    record(&mut a, 1);
    propagate(&mut a);
    if let Some(resume) = resume {
        a.land(resume);
        link_record(&mut a);
        propagate(&mut a);
    }
    a.0
}

/// Writes `r12` bytes at `rbx` and `end` to `fd`. Clobbers `r13, r14`.
fn write_line(a: &mut XAsm, fd: u32, end: &str) {
    mov_rr(a.buf(), true, R13, RBX); // at
    mov_rr(a.buf(), true, R14, R12); // len
    let again = a.here();
    test_rr(a.buf(), true, R14, R14);
    let done = a.skip_jcc(Cc::E);
    mov_imm32(a.buf(), false, RDX, 0x4000_0000);
    alu_rr(a.buf(), Alu::Cmp, true, R14, RDX);
    cmovcc(a.buf(), Cc::B, true, RDX, R14);
    mov_rr(a.buf(), true, RSI, R13);
    mov_imm32(a.buf(), false, RDI, fd as i32);
    a.import(Import::C(CFn::Write));
    test_rr(a.buf(), true, RAX, RAX);
    let failed = a.skip_jcc(Cc::LE);
    alu_rr(a.buf(), Alu::Add, true, R13, RAX);
    alu_rr(a.buf(), Alu::Sub, true, R14, RAX);
    a.back_jmp(again);
    a.land(done);
    a.land(failed);
    mov_imm32(a.buf(), false, RDI, fd as i32);
    a.text(RSI, end);
    mov_imm32(a.buf(), false, RDX, end.len() as i32);
    a.import(Import::C(CFn::Write));
}

/// Input `r10` = return PC.
/// Output: `r11` = image base, `r8d` = landing pad offset (0x7fffffff if none),
/// `eax` = line, `edx` = col (both 0 if absent). Touches only `rax, rcx, rdx, r8, r9, r10, r11`.
fn find_site() -> CompiledFn {
    let mut a = XAsm::default();
    a.addr(RCX, Target::UnwindTable);
    mov_rm(a.buf(), false, R11, Mem::base(RCX, 0)); // back offset (u32)
    mov_rm(a.buf(), false, R9, Mem::base(RCX, 4));  // count (u32)
    // image base = unwind_addr - back
    mov_rr(a.buf(), true, RAX, RCX);
    alu_rr(a.buf(), Alu::Sub, true, RAX, R11);
    mov_rr(a.buf(), true, R11, RAX);
    // rel_pc = r10 - image_base
    alu_rr(a.buf(), Alu::Sub, true, R10, R11);
    alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
    alu_rr(a.buf(), Alu::Xor, false, RDX, RDX);
    mov_imm32(a.buf(), false, R8, 0x7FFF_FFFF);
    alu_ri(a.buf(), Alu::Add, true, RCX, 8);

    let again = a.here();
    test_rr(a.buf(), false, R9, R9);
    let empty = a.skip_jcc(Cc::E);
    mov_rm(a.buf(), false, RAX, Mem::base(RCX, 0)); // entry pc (u32)
    alu_rr(a.buf(), Alu::Cmp, true, RAX, R10);
    let found = a.skip_jcc(Cc::E);
    let past = a.skip_jcc(Cc::A);
    if cleanup() {
        mov_rm(a.buf(), false, RAX, Mem::base(RCX, 4));
        alu_ri(a.buf(), Alu::Add, true, RCX, 8);
        shift_imm(a.buf(), Shift::Shr, false, RAX, 31);
        lea(a.buf(), true, RAX, Mem::index(RAX, RAX, 1, 0)); // 0 or 3
        lea(a.buf(), true, RCX, Mem::index(RCX, RAX, 2, 0)); // +0 or +12
    } else {
        alu_ri(a.buf(), Alu::Add, true, RCX, 16);
    }
    alu_ri(a.buf(), Alu::Sub, false, R9, 1);
    a.back_jmp(again);

    a.land(empty);
    a.land(past);
    alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
    ret(a.buf());

    a.land(found);
    if cleanup() {
        mov_rm(a.buf(), false, RAX, Mem::base(RCX, 4));
        alu_rr(a.buf(), Alu::And, false, R8, RAX);
        shift_imm(a.buf(), Shift::Shr, false, RAX, 31);
        test_rr(a.buf(), false, RAX, RAX);
        let none = a.skip_jcc(Cc::E);
        mov_rm(a.buf(), false, RAX, Mem::base(RCX, 8));
        mov_rm(a.buf(), false, RDX, Mem::base(RCX, 12));
        mov_rm(a.buf(), false, R9, Mem::base(RCX, 16));
        a.land(none);
    } else {
        mov_rm(a.buf(), false, RAX, Mem::base(RCX, 4));
        mov_rm(a.buf(), false, RDX, Mem::base(RCX, 8));
        mov_rm(a.buf(), false, R9, Mem::base(RCX, 12));
    }
    ret(a.buf());
    a.0
}

/// Inputs: `r10` = return PC, `r11` = caller's `rbp` frame pointer.
/// Outputs: `rsi` = `line | (place_off << 32)`, `edx` = col (bit 31 set if nonzero).
/// Preserves `rdi, rcx, r8, r9` (panic arguments).
fn find_caller() -> CompiledFn {
    let mut a = XAsm::default();
    push(a.buf(), RBP);
    mov_rr(a.buf(), true, RBP, RSP);
    alu_ri(a.buf(), Alu::Sub, true, RSP, 48);
    mov_mr(a.buf(), true, Mem::base(RBP, -8), RDI);
    mov_mr(a.buf(), true, Mem::base(RBP, -16), RCX);
    mov_mr(a.buf(), true, Mem::base(RBP, -24), R8);
    mov_mr(a.buf(), true, Mem::base(RBP, -32), R9);
    mov_mr(a.buf(), true, Mem::base(RBP, -40), R11); // frame walk pointer

    let again = a.here();
    a.call(Target::Runtime(Runtime::FindSite));
    alu_ri(a.buf(), Alu::Cmp, false, RDX, -1); // Pos::CALLER (u32::MAX)
    let found = a.skip_jcc(Cc::NE);
    mov_rm(a.buf(), true, R11, Mem::base(RBP, -40));
    mov_rm(a.buf(), true, R10, Mem::base(R11, 8)); // saved ret PC
    mov_rm(a.buf(), true, R11, Mem::base(R11, 0)); // caller's rbp
    mov_mr(a.buf(), true, Mem::base(RBP, -40), R11);
    a.back_jmp(again);

    a.land(found);
    shift_imm(a.buf(), Shift::Shl, true, R9, 32);
    mov_rr(a.buf(), false, RSI, RAX); // line (zero-extended)
    alu_rr(a.buf(), Alu::Or, true, RSI, R9);
    test_rr(a.buf(), false, RDX, RDX);
    let missing = a.skip_jcc(Cc::E);
    alu_ri(a.buf(), Alu::Or, false, RDX, i32::MIN); // bit 31 = came from FindCaller
    a.land(missing);
    mov_rm(a.buf(), true, RDI, Mem::base(RBP, -8));
    mov_rm(a.buf(), true, RCX, Mem::base(RBP, -16));
    mov_rm(a.buf(), true, R8, Mem::base(RBP, -24));
    mov_rm(a.buf(), true, R9, Mem::base(RBP, -32));
    mov_rr(a.buf(), true, RSP, RBP);
    pop(a.buf(), RBP);
    ret(a.buf());
    a.0
}

/// Top of stack holds the return PC of the call whose frame is exposed.
fn unwind() -> CompiledFn {
    let mut a = XAsm::default();
    // Abort only when the nested panic reaches the frame being cleaned.
    if threads() { alu_ri(a.buf(), Alu::Sub, true, RSP, 8); }
    panic_state(&mut a);
    if threads() { alu_ri(a.buf(), Alu::Add, true, RSP, 8); }
    mov_rm(a.buf(), true, R11, Mem::base(R10, 8));
    alu_rr(a.buf(), Alu::Cmp, true, R11, RBP);
    let other = a.skip_jcc(Cc::NE);
    pop(a.buf(), R10);
    dprintf_msg(&mut a, 2, "panic in a destructor during cleanup\nthread caused non-unwinding panic. aborting.\n");
    a.import(Import::C(CFn::Abort));
    ud2(a.buf());
    a.land(other);
    mov_mr(a.buf(), true, Mem::base(R10, 0), RBP);
    pop(a.buf(), R10); // return PC
    a.call(Target::Runtime(Runtime::FindSite));
    alu_ri(a.buf(), Alu::Cmp, false, R8, 0x7FFF_FFFF);
    let found = a.skip_jcc(Cc::NE);
    // Align stack before calling dprintf/abort
    alu_ri(a.buf(), Alu::And, true, RSP, -16);
    dprintf_msg(&mut a, 2, "panic cleanup failed: unknown return address\n");
    a.import(Import::C(CFn::Abort));
    ud2(a.buf());
    a.land(found);
    test_rr(a.buf(), true, R8, R8);
    let main = a.skip_jcc(Cc::E);
    alu_rr(a.buf(), Alu::Add, true, R8, R11);
    jmp_reg(a.buf(), R8);
    a.land(main);
    alu_ri(a.buf(), Alu::And, true, RSP, -16);
    exit_101(&mut a);
    a.0
}

/// `rdi` = ptr, `rsi` = len.
/// Print helpers have no saved registers besides rbp.
fn print_cleanup(a: &mut XAsm) {
    if !cleanup() { return }
    let pc = a.here() as u32;
    let normal = a.skip_jmp();
    let pad = a.here() as u32;
    a.0.unwind.push((pc, pad));
    mov_rr(a.buf(), true, RSP, RBP);
    pop(a.buf(), RBP);
    a.jmp(Target::Runtime(Runtime::Unwind));
    a.land(normal);
}

fn print_bytes() -> CompiledFn {
    let mut a = XAsm::default();
    push(a.buf(), RBP);
    mov_rr(a.buf(), true, RBP, RSP);
    alu_ri(a.buf(), Alu::Sub, true, RSP, 16);
    mov_mr(a.buf(), true, Mem::base(RBP, -8), RDI);
    mov_mr(a.buf(), true, Mem::base(RBP, -16), RSI);
    a.import(Import::C(CFn::Stdout));
    mov_rm(a.buf(), true, RCX, Mem::base(RAX, 0)); // FILE* stdout
    mov_rm(a.buf(), true, RDI, Mem::base(RBP, -8));
    mov_imm32(a.buf(), false, RSI, 1);
    mov_rm(a.buf(), true, RDX, Mem::base(RBP, -16));
    a.import(Import::C(CFn::Fwrite));
    alu_rm(a.buf(), Alu::Cmp, true, RAX, Mem::base(RBP, -16));
    let ok = a.skip_jcc(Cc::E);
    a.call(Target::Runtime(Runtime::PrintError));
    print_cleanup(&mut a);
    a.land(ok);
    alu_ri(a.buf(), Alu::Add, true, RSP, 16);
    pop(a.buf(), RBP);
    ret(a.buf());
    a.0
}

fn print_error() -> CompiledFn {
    let mut a = XAsm::default();
    push(a.buf(), RBP);
    mov_rr(a.buf(), true, RBP, RSP);
    alu_ri(a.buf(), Alu::Sub, true, RSP, 16);
    a.import(Import::C(CFn::Errno));
    mov_rm(a.buf(), false, RDI, Mem::base(RAX, 0));
    alu_ri(a.buf(), Alu::Cmp, false, RDI, 9); // EBADF
    let closed = a.skip_jcc(Cc::E);
    mov_mr(a.buf(), false, Mem::base(RBP, -4), RDI);
    // Room for the message, below what is kept above.
    alu_ri(a.buf(), Alu::Sub, true, RSP, 1024);
    mov_rr(a.buf(), true, RSI, RSP);
    mov_mi(a.buf(), true, Mem::base(RSP, 0), 0);
    mov_imm32(a.buf(), false, RDX, 1024);
    a.import(Import::C(CFn::StrerrorR));
    mov_rr(a.buf(), true, RDX, RSP);
    mov_rm(a.buf(), false, RCX, Mem::base(RBP, -4));
    dprintf_msg(&mut a, 2, "failed printing to stdout: %s (os error %d)\n");
    if cleanup() {
        if threads() {
            mov_mr(a.buf(), true, Mem::base(RBP, -8), RBX);
            a.text(RBX, "failed printing to stdout");
            mov_imm32(a.buf(), false, RDI, 40);
            a.import(Import::C(CFn::Malloc));
            mov_mi(a.buf(), true, Mem::base(RAX, 8), 0);
            mov_mr(a.buf(), true, Mem::base(RAX, 16), RBX);
            mov_mi(a.buf(), true, Mem::base(RAX, 24), 0);
            mov_mi(a.buf(), true, Mem::base(RAX, 32), 0);
            mov_rr(a.buf(), true, RBX, RAX);
            link_record(&mut a);
            mov_rm(a.buf(), true, RBX, Mem::base(RBP, -8));
        }
        panic_state(&mut a);
        mov_rm(a.buf(), true, R11, Mem::base(R10, 0));
        mov_mr(a.buf(), true, Mem::base(R10, 8), R11);
        mov_mi(a.buf(), true, Mem::base(R10, 0), 1);
        mov_rr(a.buf(), true, RSP, RBP);
        pop(a.buf(), RBP);
        a.jmp(Target::Runtime(Runtime::Unwind));
    } else { exit_101(&mut a); }
    a.land(closed);
    alu_ri(a.buf(), Alu::Add, true, RSP, 16);
    pop(a.buf(), RBP);
    ret(a.buf());
    a.0
}

fn print_float(mode: u32) -> CompiledFn {
    let mut a = XAsm::default();
    push(a.buf(), RBP);
    mov_rr(a.buf(), true, RBP, RSP);
    alu_ri(a.buf(), Alu::Sub, true, RSP, FORMAT_ROOM as i32);
    mov_rr(a.buf(), true, RDI, RSP);
    mov_imm32(a.buf(), false, RDX, mode as i32);
    a.call(Target::Runtime(Runtime::FormatF64));
    mov_rr(a.buf(), true, RDI, RSP);
    mov_rr(a.buf(), true, RSI, RAX);
    a.call(Target::Runtime(Runtime::PrintBytes));
    print_cleanup(&mut a);
    alu_ri(a.buf(), Alu::Add, true, RSP, FORMAT_ROOM as i32);
    pop(a.buf(), RBP);
    ret(a.buf());
    a.0
}

fn pack_letters(text: &str) -> u64 {
    text.bytes().rev().fold(0u64, |v, c| v << 8 | c as u64)
}

/// Writes unsigned `rsi` into `rdi`, with leading `'-'` if `ecx != 0`, and trailing `".0"` if `edx == FORMAT_DEBUG`.
/// Returns written length in `rax`. Leaf routine (clobbers caller-saved regs only).
fn write_digits(a: &mut XAsm) {
    const FAR: i32 = 64;
    // r8 = write cursor starting at rdi + FAR (building backwards)
    lea(a.buf(), true, R8, Mem::base(RDI, FAR));
    mov_rr(a.buf(), true, R9, RSI); // n
    mov_imm64(a.buf(), R10, 0x28F5_C28F_5C28_F5C3);

    let again = a.here();
    // q = ((n >> 2) * magic) >> 66  (exact n / 100)
    mov_rr(a.buf(), true, RAX, R9);
    shift_imm(a.buf(), Shift::Shr, true, RAX, 2);
    mul1(a.buf(), true, R10); // rdx = high 64 bits
    shift_imm(a.buf(), Shift::Shr, true, RDX, 2); // rdx = q
    // rem = n - q * 100
    imul_rri(a.buf(), true, R11, RDX, 100);
    alu_rr(a.buf(), Alu::Sub, true, R9, R11); // r9 = rem (0..99)
    // d1 = (rem * 103) >> 10; d0 = rem - d1 * 10
    imul_rri(a.buf(), false, RAX, R9, 103);
    shift_imm(a.buf(), Shift::Shr, false, RAX, 10);
    imul_rri(a.buf(), false, R11, RAX, 10);
    alu_rr(a.buf(), Alu::Sub, false, R9, R11);
    shift_imm(a.buf(), Shift::Shl, false, R9, 8);
    alu_rr(a.buf(), Alu::Or, false, R9, RAX);
    alu_ri(a.buf(), Alu::Or, false, R9, 0x3030);
    alu_ri(a.buf(), Alu::Sub, true, R8, 2);
    mov_mr16(a.buf(), Mem::base(R8, 0), R9);
    mov_rr(a.buf(), true, R9, RDX);
    test_rr(a.buf(), true, R9, R9);
    a.back_jcc(Cc::NE, again);

    // Strip leading '0' if two digits were emitted for a 1-digit remainder.
    movzx_rm8(a.buf(), RAX, Mem::base(R8, 0));
    alu_ri(a.buf(), Alu::Cmp, false, RAX, b'0' as i32);
    lea(a.buf(), true, R9, Mem::base(R8, 1));
    cmovcc(a.buf(), Cc::E, true, R8, R9);

    test_ri(a.buf(), false, RCX, 1);
    let positive = a.skip_jcc(Cc::E);
    alu_ri(a.buf(), Alu::Sub, true, R8, 1);
    mov_mi8(a.buf(), Mem::base(R8, 0), b'-' as i8);
    a.land(positive);

    lea(a.buf(), true, R9, Mem::base(RDI, FAR));
    // Note: `edx` (mode) was clobbered by `mul1`, so callers pass `debug` in `r11`?
    // Wait: we saved `mode`? Let's pass `debug` in `rcx` bit 1 (`ecx & 2`) and `neg` in `ecx & 1`!
    test_ri(a.buf(), false, RCX, 2);
    let plain = a.skip_jcc(Cc::E);
    mov_mi16(a.buf(), Mem::base(R9, 0), pack_letters(".0") as i16);
    alu_ri(a.buf(), Alu::Add, true, R9, 2);
    a.land(plain);

    // Copy 24 bytes (covers max 22 bytes: "-9007199254740992.0" / "-9223372036854775808") from [r8] to [rdi].
    movdqu_rm(a.buf(), XMM1, Mem::base(R8, 0));
    mov_rm(a.buf(), true, RAX, Mem::base(R8, 16));
    movdqu_mr(a.buf(), Mem::base(RDI, 0), XMM1);
    mov_mr(a.buf(), true, Mem::base(RDI, 16), RAX);
    mov_rr(a.buf(), true, RAX, R9);
    alu_rr(a.buf(), Alu::Sub, true, RAX, R8);
    ret(a.buf());
}

/// `Runtime::FormatInt`: `rdi=buf`, `rsi=val`, `edx=mode` -> length in `rax`.
fn format_int() -> CompiledFn {
    let mut a = XAsm::default();
    alu_rr(a.buf(), Alu::Xor, false, RCX, RCX); // flags: bit 0 = neg, bit 1 = debug (always 0 for ints)
    alu_ri(a.buf(), Alu::Cmp, false, RDX, FORMAT_UNSIGNED as i32);
    let unsigned = a.skip_jcc(Cc::E);
    alu_ri(a.buf(), Alu::Cmp, false, RDX, FORMAT_I32 as i32);
    let boolean = a.skip_jcc(Cc::A);
    let is_i64 = a.skip_jcc(Cc::B);
    movsxd_rr(a.buf(), RSI, RSI);
    a.land(is_i64);
    mov_rr(a.buf(), true, RCX, RSI);
    shift_imm(a.buf(), Shift::Shr, true, RCX, 63);
    mov_rr(a.buf(), true, RAX, RSI);
    neg(a.buf(), true, RAX);
    test_rr(a.buf(), true, RSI, RSI);
    cmovcc(a.buf(), Cc::S, true, RSI, RAX);

    a.land(unsigned);
    write_digits(&mut a);

    a.land(boolean);
    mov_imm64(a.buf(), RAX, pack_letters("false"));
    mov_imm64(a.buf(), R9, pack_letters("true"));
    test_rr(a.buf(), true, RSI, RSI);
    cmovcc(a.buf(), Cc::NE, true, RAX, R9);
    mov_mr(a.buf(), true, Mem::base(RDI, 0), RAX);
    mov_imm32(a.buf(), false, RAX, 5);
    alu_rr(a.buf(), Alu::Sub, true, RAX, RSI);
    ret(a.buf());
    a.0
}

/// `Runtime::FormatF64`: `rdi=buf`, `edx=mode`, `xmm0=val` -> length in `rax`.
fn format() -> CompiledFn {
    let mut a = XAsm::default();
    alu_ri(a.buf(), Alu::Cmp, false, RDX, FORMAT_FIXED as i32);
    let fixed = a.skip_jcc(Cc::AE);

    alu_ri(a.buf(), Alu::Cmp, false, RDX, FORMAT_F32 as i32);
    let decimal_f32 = a.skip_jcc(Cc::AE);

    // Fast path: whole f64 with |x| < 2^53.
    cvttfp2si(a.buf(), false, true, RSI, XMM0);
    cvtsi2fp(a.buf(), false, true, XMM1, RSI);
    mov_gx(a.buf(), true, R8, XMM0); // r8 = f64 bits
    mov_rr(a.buf(), true, RCX, R8);
    shift_imm(a.buf(), Shift::Shr, true, RCX, 63); // bit 0 = sign
    // Pack debug flag into bit 1 of rcx (`edx` is 0 or 1).
    lea(a.buf(), false, RCX, Mem::index(RCX, RDX, 1, 0));
    ucomisd(a.buf(), XMM0, XMM1);
    let not_whole_p = a.skip_jcc(Cc::P);
    let not_whole_ne = a.skip_jcc(Cc::NE);
    mov_rr(a.buf(), true, RAX, RSI);
    neg(a.buf(), true, RAX);
    test_rr(a.buf(), true, RSI, RSI);
    cmovcc(a.buf(), Cc::S, true, RSI, RAX);
    mov_rr(a.buf(), true, RAX, RSI);
    shift_imm(a.buf(), Shift::Shr, true, RAX, 53);
    test_rr(a.buf(), true, RAX, RAX);
    let large_whole = a.skip_jcc(Cc::NE);
    let zero_digits = a.here();
    write_digits(&mut a);

    a.land(not_whole_p);
    a.land(not_whole_ne);
    a.land(large_whole);
    // Check if finite: exp = (bits << 1) >> 53 == 0x7FF
    mov_rr(a.buf(), true, R9, R8);
    shift_imm(a.buf(), Shift::Shl, true, R9, 1);
    shift_imm(a.buf(), Shift::Shr, true, R9, 53);
    alu_ri(a.buf(), Alu::Cmp, true, R9, 0x7FF);
    let not_finite_f64 = a.skip_jcc(Cc::E);

    // Unpack f64 into Schubfach inputs:
    //   rdi=buf, edx=debug(0/1), ecx=neg(0/1), r8=c, r9=q, r10=lower_b
    mov_rr(a.buf(), true, RCX, R8);
    shift_imm(a.buf(), Shift::Shr, true, RCX, 63);
    mov_imm64(a.buf(), RAX, 0x000F_FFFF_FFFF_FFFF);
    alu_rr(a.buf(), Alu::And, true, R8, RAX); // c = mantissa
    test_rr(a.buf(), true, R9, R9);
    let f64_sub = a.skip_jcc(Cc::E);
    // Normal: lower_b = (c == 0 && exp > 1)
    test_rr(a.buf(), true, R8, R8);
    setcc(a.buf(), Cc::E, R10);
    movzx_rr8(a.buf(), R10, R10);
    alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
    alu_ri(a.buf(), Alu::Cmp, true, R9, 1);
    cmovcc(a.buf(), Cc::BE, true, R10, RAX);
    mov_imm64(a.buf(), RAX, 1u64 << 52);
    alu_rr(a.buf(), Alu::Or, true, R8, RAX);
    alu_ri(a.buf(), Alu::Sub, true, R9, 1075);
    let to_schub1 = a.skip_jmp();
    a.land(f64_sub);
    alu_rr(a.buf(), Alu::Xor, false, R10, R10);
    mov_imm32(a.buf(), true, R9, -1074);
    let to_schub2 = a.skip_jmp();

    // f32 path: edx is FORMAT_F32 (2) or FORMAT_F32_DEBUG (3), xmm0 has f32.
    a.land(decimal_f32);
    alu_ri(a.buf(), Alu::And, false, RDX, 1); // debug (0/1)
    mov_gx(a.buf(), false, R8, XMM0); // f32 bits in r8d
    mov_rr(a.buf(), false, RCX, R8);
    shift_imm(a.buf(), Shift::Shr, false, RCX, 31); // sign
    mov_rr(a.buf(), false, R9, R8);
    shift_imm(a.buf(), Shift::Shr, false, R9, 23);
    alu_ri(a.buf(), Alu::And, false, R9, 0xFF); // exp
    alu_ri(a.buf(), Alu::And, false, R8, 0x007F_FFFF); // mantissa
    alu_ri(a.buf(), Alu::Cmp, false, R9, 0xFF);
    let f32_special = a.skip_jcc(Cc::E);
    test_rr(a.buf(), false, R9, R9);
    let f32_norm = a.skip_jcc(Cc::NE);
    test_rr(a.buf(), false, R8, R8);
    let f32_sub = a.skip_jcc(Cc::NE);
    // +-0.0f32 -> write_digits with rsi=0, rcx = sign | (debug << 1)
    lea(a.buf(), false, RCX, Mem::index(RCX, RDX, 1, 0));
    alu_rr(a.buf(), Alu::Xor, false, RSI, RSI);
    a.back_jmp(zero_digits);

    a.land(f32_sub);
    alu_rr(a.buf(), Alu::Xor, false, R10, R10);
    mov_imm32(a.buf(), true, R9, -149);
    let to_schub3 = a.skip_jmp();

    a.land(f32_norm);
    test_rr(a.buf(), true, R8, R8);
    setcc(a.buf(), Cc::E, R10);
    movzx_rr8(a.buf(), R10, R10);
    alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
    alu_ri(a.buf(), Alu::Cmp, true, R9, 1);
    cmovcc(a.buf(), Cc::BE, true, R10, RAX);
    alu_ri(a.buf(), Alu::Or, true, R8, 1 << 23);
    alu_ri(a.buf(), Alu::Sub, true, R9, 150);

    a.land(to_schub1);
    a.land(to_schub2);
    a.land(to_schub3);
    write_shortest(&mut a);
    a.left();

    // Special values: NaN / inf / -inf.
    a.land(f32_special);
    cvtss2sd(a.buf(), XMM0, XMM0);
    mov_gx(a.buf(), true, R8, XMM0);
    a.land(not_finite_f64);
    let special = a.here();
    mov_imm64(a.buf(), R9, pack_letters("NaN"));
    mov_imm32(a.buf(), false, RAX, 3);
    ucomisd(a.buf(), XMM0, XMM0);
    let is_nan = a.skip_jcc(Cc::P);
    mov_imm64(a.buf(), R9, pack_letters("inf"));
    test_rr(a.buf(), true, R8, R8);
    let is_pos = a.skip_jcc(Cc::NS);
    mov_imm64(a.buf(), R9, pack_letters("-inf"));
    mov_imm32(a.buf(), false, RAX, 4);
    a.land(is_nan);
    a.land(is_pos);
    mov_mr(a.buf(), false, Mem::base(RDI, 0), R9);
    ret(a.buf());

    // Fixed-precision formatting (`%.Nf`): calls `snprintf(buf, digits + FORMAT_ROOM, "%.*f", digits, xmm0)`.
    a.land(fixed);
    mov_gx(a.buf(), true, R8, XMM0);
    mov_rr(a.buf(), true, R9, R8);
    shift_imm(a.buf(), Shift::Shl, true, R9, 1);
    shift_imm(a.buf(), Shift::Shr, true, R9, 53);
    alu_ri(a.buf(), Alu::Cmp, true, R9, 0x7FF);
    let fixed_special = a.skip_jcc(Cc::E);
    a.enter();
    alu_ri(a.buf(), Alu::Sub, false, RDX, FORMAT_FIXED as i32);
    mov_rr(a.buf(), false, RCX, RDX); // digits
    lea(a.buf(), true, RSI, Mem::base(RCX, FORMAT_ROOM as i32)); // max size
    a.text(RDX, "%.*f");
    mov_imm32(a.buf(), false, RAX, 1); // 1 XMM argument
    a.import(Import::Snprintf);
    mov_rr(a.buf(), false, RAX, RAX); // zero-extend int -> usize
    pop(a.buf(), RBP);
    ret(a.buf());
    a.left();

    a.land(fixed_special);
    a.back_jmp(special);
    a.0
}

/// Exact Schubfach shortest-decimal formatter on x86-64 (reuses `pow10_table()`).
/// Entry: `rdi=buf`, `edx=debug(0/1)`, `ecx=neg(0/1)`, `r8=c`, `r9=q`, `r10=lower_b`.
fn write_shortest(a: &mut XAsm) {
    // Save callee-saved regs so we have plenty of registers alongside rax/rdx/rcx for mul1/shifts.
    a.enter();
    push(a.buf(), RBX);
    push(a.buf(), R12);
    push(a.buf(), R13);
    push(a.buf(), R14);
    push(a.buf(), R15);
    alu_ri(a.buf(), Alu::Sub, true, RSP, 40); // keeps RSP 16-byte aligned (5 pushes + 40 = 80)

    // Stack locals:
    // [rbp - 48]: buf (rdi)
    // [rbp - 56]: debug (edx)
    // [rbp - 64]: neg (ecx)
    // [rbp - 72]: odd (c & 1)
    // [rbp - 80]: k (exp_k)
    mov_mr(a.buf(), true, Mem::base(RBP, -48), RDI);
    mov_mr(a.buf(), true, Mem::base(RBP, -56), RDX);
    mov_mr(a.buf(), true, Mem::base(RBP, -64), RCX);

    // odd = c & 1
    mov_rr(a.buf(), true, RAX, R8);
    alu_ri(a.buf(), Alu::And, true, RAX, 1);
    mov_mr(a.buf(), true, Mem::base(RBP, -72), RAX);

    // r12 = cb = c << 2, r13 = cbl = cb - 2 + lower_b, r14 = cbr = cb + 2
    mov_rr(a.buf(), true, R12, R8);
    shift_imm(a.buf(), Shift::Shl, true, R12, 2);
    lea(a.buf(), true, R14, Mem::base(R12, 2));
    lea(a.buf(), true, R13, Mem::index(R12, R10, 0, -2));

    // k = (q * 1_262_611 - (lower_b ? 524_031 : 0)) >> 22
    imul_rri(a.buf(), true, RAX, R9, 1_262_611);
    lea(a.buf(), true, RDX, Mem::base(RAX, -524_031));
    test_rr(a.buf(), true, R10, R10);
    cmovcc(a.buf(), Cc::NE, true, RAX, RDX);
    shift_imm(a.buf(), Shift::Sar, true, RAX, 22);
    mov_mr(a.buf(), true, Mem::base(RBP, -80), RAX); // k

    // neg_k = -k (in rbx); h = q + ((neg_k * 1_741_647) >> 19) + 1 (in rcx)
    mov_rr(a.buf(), true, RBX, RAX);
    neg(a.buf(), true, RBX);
    imul_rri(a.buf(), true, RCX, RBX, 1_741_647);
    shift_imm(a.buf(), Shift::Sar, true, RCX, 19);
    alu_rr(a.buf(), Alu::Add, true, RCX, R9);
    alu_ri(a.buf(), Alu::Add, true, RCX, 1);
    shift_cl(a.buf(), Shift::Shl, true, R12);
    shift_cl(a.buf(), Shift::Shl, true, R13);
    shift_cl(a.buf(), Shift::Shl, true, R14);

    // idx = neg_k + 308 (in rbx); q_idx = (idx * 2341) >> 16 (in r10); r = idx - 28 * q_idx (in r11)
    alu_ri(a.buf(), Alu::Add, true, RBX, 308);
    imul_rri(a.buf(), true, R10, RBX, 2341);
    shift_imm(a.buf(), Shift::Shr, true, R10, 16);
    imul_rri(a.buf(), true, RAX, R10, 28);
    mov_rr(a.buf(), true, R11, RBX);
    alu_rr(a.buf(), Alu::Sub, true, R11, RAX);

    // Load coarse (c0 -> r9, c1 -> r8) from pow10_table (r15 = table base).
    a.table(R15, pow10_table());
    mov_rr(a.buf(), true, RAX, R10);
    shift_imm(a.buf(), Shift::Shl, true, RAX, 4);
    mov_rm(a.buf(), true, R9, Mem::index(R15, RAX, 0, 0)); // c0
    mov_rm(a.buf(), true, R8, Mem::index(R15, RAX, 0, 8)); // c1

    test_rr(a.buf(), true, R11, R11);
    let mul_pow5 = a.skip_jcc(Cc::NE);
    // r == 0: g0 = (c0 >> 1) | (c1 << 63); g1 = c1 >> 1
    shrd_imm(a.buf(), true, R9, R8, 1);
    shift_imm(a.buf(), Shift::Shr, true, R8, 1);
    let got_base_g = a.skip_jmp();

    a.land(mul_pow5);
    // f = pow5[r] in rsi
    mov_rm(a.buf(), true, RSI, Mem::index(R15, R11, 3, 368));
    // a = c0 * f -> rdx:rax (lo_hi:p0), save p0 in rdi, lo_hi in r10
    mov_rr(a.buf(), true, RAX, R9);
    mul1(a.buf(), true, RSI);
    mov_rr(a.buf(), true, RDI, RAX); // p0
    mov_rr(a.buf(), true, R10, RDX); // lo_hi
    // b = c1 * f -> rdx:rax (hi_hi:hi_lo)
    mov_rr(a.buf(), true, RAX, R8);
    mul1(a.buf(), true, RSI);
    // p1 = hi_lo + lo_hi -> rax; p2 = hi_hi + carry -> rdx
    alu_rr(a.buf(), Alu::Add, true, RAX, R10);
    alu_ri(a.buf(), Alu::Adc, true, RDX, 0);
    // r8 = p2, r9 = p1, rdi = p0
    mov_rr(a.buf(), true, R8, RDX);
    mov_rr(a.buf(), true, R9, RAX);
    // lz = 63 - bsr(p2) (p2 is guaranteed nonzero!)
    bsr(a.buf(), true, RCX, R8);
    alu_ri(a.buf(), Alu::Xor, true, RCX, 63);
    test_rr(a.buf(), true, RCX, RCX);
    let lz_not_0 = a.skip_jcc(Cc::NE);
    shrd_imm(a.buf(), true, R9, R8, 1);
    shift_imm(a.buf(), Shift::Shr, true, R8, 1);
    let got_base_g2 = a.skip_jmp();

    a.land(lz_not_0);
    alu_ri(a.buf(), Alu::Sub, true, RCX, 1);
    let lz_was_1 = a.skip_jcc(Cc::E);
    // s = lz - 1 in cl: (p2, p1) <<= s from (p1, p0)
    shld_cl(a.buf(), true, R8, R9);
    shld_cl(a.buf(), true, R9, RDI);
    a.land(lz_was_1);
    a.land(got_base_g);
    a.land(got_base_g2);

    // Apply 1-bit correction from POW10_MASK[idx] (idx in rbx):
    // corr = ((mask[idx >> 3] >> (idx & 7)) & 1) + 1
    mov_rr(a.buf(), true, RAX, RBX);
    shift_imm(a.buf(), Shift::Shr, true, RAX, 3);
    movzx_rm8(a.buf(), RAX, Mem::index(R15, RAX, 0, 592));
    mov_rr(a.buf(), false, RCX, RBX);
    alu_ri(a.buf(), Alu::And, false, RCX, 7);
    shift_cl(a.buf(), Shift::Shr, false, RAX);
    alu_ri(a.buf(), Alu::And, false, RAX, 1);
    alu_ri(a.buf(), Alu::Add, true, RAX, 1);
    alu_rr(a.buf(), Alu::Add, true, R9, RAX); // g0 += corr
    alu_ri(a.buf(), Alu::Adc, true, R8, 0);   // g1 += carry

    // 4. rop(g1=r8, g0=r9, cp) on r12 (vb), r13 (vbl), r14 (vbr).
    for r in [R12, R13, R14] {
        // u128(g0) * r -> hi in r10
        mov_rr(a.buf(), true, RAX, R9);
        mul1(a.buf(), true, r);
        mov_rr(a.buf(), true, R10, RDX);
        // u128(g1) * r -> lo in rax, hi in rdx
        mov_rr(a.buf(), true, RAX, R8);
        mul1(a.buf(), true, r);
        alu_rr(a.buf(), Alu::Add, true, RAX, R10); // mid
        alu_ri(a.buf(), Alu::Adc, true, RDX, 0);   // top
        // res = (top << 1) | (mid >> 63); res |= ((mid << 1) != 0)
        shld_imm(a.buf(), true, RDX, RAX, 1);
        shift_imm(a.buf(), Shift::Shl, true, RAX, 1);
        lea(a.buf(), true, RCX, Mem::base(RDX, 0));
        alu_ri(a.buf(), Alu::Or, true, RCX, 1);
        test_rr(a.buf(), true, RAX, RAX);
        cmovcc(a.buf(), Cc::NE, true, RDX, RCX);
        mov_rr(a.buf(), true, r, RDX);
    }

    // 5. Schubfach candidate selection -> (digits: r8, exp_k: r11).
    mov_rm(a.buf(), true, RAX, Mem::base(RBP, -72)); // odd
    mov_rm(a.buf(), true, R11, Mem::base(RBP, -80)); // k
    alu_rr(a.buf(), Alu::Add, true, R13, RAX);       // lower = vbl + odd
    alu_rr(a.buf(), Alu::Sub, true, R14, RAX);       // upper = vbr - odd
    mov_rr(a.buf(), true, R8, R12);
    shift_imm(a.buf(), Shift::Shr, true, R8, 2);     // s = vb >> 2
    alu_ri(a.buf(), Alu::Cmp, true, R8, 10);
    let try_sw = a.skip_jcc(Cc::B);

    // q10 = s / 10 (via magic 0xCCCC_CCCC_CCCC_CCCD)
    mov_imm64(a.buf(), RCX, 0xCCCC_CCCC_CCCC_CCCD);
    mov_rr(a.buf(), true, RAX, R8);
    mul1(a.buf(), true, RCX);
    shift_imm(a.buf(), Shift::Shr, true, RDX, 3); // rdx = q10
    imul_rri(a.buf(), true, R9, RDX, 10);         // sp10 = 10 * q10
    lea(a.buf(), true, R10, Mem::base(R9, 10));   // tp10 = sp10 + 10
    // upin = lower <= (sp10 << 2)
    shift_imm(a.buf(), Shift::Shl, true, R9, 2);
    alu_rr(a.buf(), Alu::Cmp, true, R13, R9);
    setcc(a.buf(), Cc::BE, RAX);
    movzx_rr8(a.buf(), RAX, RAX);
    // wpin = (tp10 << 2) <= upper
    shift_imm(a.buf(), Shift::Shl, true, R10, 2);
    alu_rr(a.buf(), Alu::Cmp, true, R14, R10);
    setcc(a.buf(), Cc::AE, RCX);
    movzx_rr8(a.buf(), RCX, RCX);
    alu_rr(a.buf(), Alu::Cmp, false, RAX, RCX);
    let try_sw2 = a.skip_jcc(Cc::E);
    // Pick q10 if upin else q10 + 1; k += 1
    lea(a.buf(), true, R9, Mem::base(RDX, 1));
    test_rr(a.buf(), false, RAX, RAX);
    cmovcc(a.buf(), Cc::E, true, RDX, R9);
    mov_rr(a.buf(), true, R8, RDX);
    alu_ri(a.buf(), Alu::Add, true, R11, 1);
    let got_dec = a.skip_jmp();

    a.land(try_sw);
    a.land(try_sw2);
    // Try u = s (r8), w = s + 1 (r9).
    lea(a.buf(), true, R9, Mem::base(R8, 1));
    mov_rr(a.buf(), true, RAX, R8);
    shift_imm(a.buf(), Shift::Shl, true, RAX, 2);
    alu_rr(a.buf(), Alu::Cmp, true, R13, RAX);
    setcc(a.buf(), Cc::BE, R10); // uin
    movzx_rr8(a.buf(), R10, R10);
    mov_rr(a.buf(), true, RAX, R9);
    shift_imm(a.buf(), Shift::Shl, true, RAX, 2);
    alu_rr(a.buf(), Alu::Cmp, true, R14, RAX);
    setcc(a.buf(), Cc::AE, RCX); // win
    movzx_rr8(a.buf(), RCX, RCX);
    alu_rr(a.buf(), Alu::Cmp, false, R10, RCX);
    let tie = a.skip_jcc(Cc::E);
    test_rr(a.buf(), false, R10, R10);
    cmovcc(a.buf(), Cc::E, true, R8, R9);
    let got_dec2 = a.skip_jmp();

    a.land(tie);
    // Rust breaks exact ties away from zero: pick u iff vb < (u + w) * 2, else w.
    lea(a.buf(), true, RAX, Mem::index(R8, R9, 0, 0));
    shift_imm(a.buf(), Shift::Shl, true, RAX, 1);
    alu_rr(a.buf(), Alu::Cmp, true, R12, RAX);
    cmovcc(a.buf(), Cc::AE, true, R8, R9);

    // 6. Convert r8 (1..17 digits) to ASCII at [buf + FORMAT_ROOM - nd .. buf + FORMAT_ROOM).
    a.land(got_dec);
    a.land(got_dec2);
    mov_rm(a.buf(), true, RDI, Mem::base(RBP, -48)); // buf
    lea(a.buf(), true, R9, Mem::base(RDI, FORMAT_ROOM as i32));  // start cursor
    mov_rr(a.buf(), true, R10, R9);                              // end cursor
    mov_imm64(a.buf(), RCX, 0xCCCC_CCCC_CCCC_CCCD);
    let digit_loop = a.here();
    mov_rr(a.buf(), true, RAX, R8);
    mul1(a.buf(), true, RCX);
    shift_imm(a.buf(), Shift::Shr, true, RDX, 3); // q = r8 / 10
    imul_rri(a.buf(), true, RAX, RDX, 10);
    alu_rr(a.buf(), Alu::Sub, true, R8, RAX);     // rem = r8 - 10 * q
    alu_ri(a.buf(), Alu::Add, false, R8, b'0' as i32);
    alu_ri(a.buf(), Alu::Sub, true, R9, 1);
    mov_mr8(a.buf(), Mem::base(R9, 0), R8);
    mov_rr(a.buf(), true, R8, RDX);
    test_rr(a.buf(), true, R8, R8);
    a.back_jcc(Cc::NE, digit_loop);

    // Drop trailing '0's.
    let drop_zeros = a.here();
    movzx_rm8(a.buf(), RAX, Mem::base(R10, -1));
    alu_ri(a.buf(), Alu::Cmp, false, RAX, b'0' as i32);
    let zeros_done = a.skip_jcc(Cc::NE);
    alu_ri(a.buf(), Alu::Sub, true, R10, 1);
    alu_ri(a.buf(), Alu::Add, true, R11, 1);
    a.back_jmp(drop_zeros);
    a.land(zeros_done);

    // r9..r10 = digits, r12 = nd = r10 - r9 (1..=17), r13 = sci_exp = k + nd - 1, r14 = write ptr (starts at buf).
    mov_rr(a.buf(), true, R12, R10);
    alu_rr(a.buf(), Alu::Sub, true, R12, R9);
    lea(a.buf(), true, R13, Mem::index(R11, R12, 0, -1));
    mov_rr(a.buf(), true, R14, RDI);

    mov_rm(a.buf(), true, RAX, Mem::base(RBP, -64)); // neg
    test_rr(a.buf(), true, RAX, RAX);
    let pos_sign = a.skip_jcc(Cc::E);
    mov_mi8(a.buf(), Mem::base(R14, 0), b'-' as i8);
    alu_ri(a.buf(), Alu::Add, true, R14, 1);
    a.land(pos_sign);

    // `{:?}` uses scientific notation unless sci_exp is in -4..=15.
    mov_rm(a.buf(), true, RDX, Mem::base(RBP, -56)); // debug (0/1)
    test_rr(a.buf(), true, RDX, RDX);
    let fixed_mode = a.skip_jcc(Cc::E);
    lea(a.buf(), true, RAX, Mem::base(R13, 4));
    alu_ri(a.buf(), Alu::Cmp, true, RAX, 20);
    let fixed_mode2 = a.skip_jcc(Cc::B);

    // Scientific notation: d0 [. d1..dn] e [-] exp
    movzx_rm8(a.buf(), RAX, Mem::base(R9, 0));
    mov_mr8(a.buf(), Mem::base(R14, 0), RAX);
    alu_ri(a.buf(), Alu::Add, true, R9, 1);
    alu_ri(a.buf(), Alu::Add, true, R14, 1);
    alu_ri(a.buf(), Alu::Cmp, true, R12, 1);
    let one_digit = a.skip_jcc(Cc::E);
    mov_mi8(a.buf(), Mem::base(R14, 0), b'.' as i8);
    alu_ri(a.buf(), Alu::Add, true, R14, 1);
    let sci_copy = a.here();
    movzx_rm8(a.buf(), RAX, Mem::base(R9, 0));
    mov_mr8(a.buf(), Mem::base(R14, 0), RAX);
    alu_ri(a.buf(), Alu::Add, true, R9, 1);
    alu_ri(a.buf(), Alu::Add, true, R14, 1);
    alu_rr(a.buf(), Alu::Cmp, true, R9, R10);
    a.back_jcc(Cc::B, sci_copy);
    a.land(one_digit);

    mov_mi8(a.buf(), Mem::base(R14, 0), b'e' as i8);
    alu_ri(a.buf(), Alu::Add, true, R14, 1);
    test_rr(a.buf(), true, R13, R13);
    let exp_pos = a.skip_jcc(Cc::NS);
    mov_mi8(a.buf(), Mem::base(R14, 0), b'-' as i8);
    alu_ri(a.buf(), Alu::Add, true, R14, 1);
    neg(a.buf(), true, R13);
    a.land(exp_pos);

    // Write 1..3 digits of unsigned exp (r13 in 0..=324).
    alu_ri(a.buf(), Alu::Cmp, true, R13, 100);
    let lt_100 = a.skip_jcc(Cc::B);
    imul_rri(a.buf(), false, RAX, R13, 41);
    shift_imm(a.buf(), Shift::Shr, false, RAX, 12); // d2 = exp / 100
    imul_rri(a.buf(), false, RCX, RAX, 100);
    alu_rr(a.buf(), Alu::Sub, false, R13, RCX);
    alu_ri(a.buf(), Alu::Add, false, RAX, b'0' as i32);
    mov_mr8(a.buf(), Mem::base(R14, 0), RAX);
    alu_ri(a.buf(), Alu::Add, true, R14, 1);
    let two_digits = a.skip_jmp();
    a.land(lt_100);
    alu_ri(a.buf(), Alu::Cmp, true, R13, 10);
    let lt_10 = a.skip_jcc(Cc::B);
    a.land(two_digits);
    imul_rri(a.buf(), false, RAX, R13, 103);
    shift_imm(a.buf(), Shift::Shr, false, RAX, 10); // d1 = exp / 10
    imul_rri(a.buf(), false, RCX, RAX, 10);
    alu_rr(a.buf(), Alu::Sub, false, R13, RCX);
    alu_ri(a.buf(), Alu::Add, false, RAX, b'0' as i32);
    mov_mr8(a.buf(), Mem::base(R14, 0), RAX);
    alu_ri(a.buf(), Alu::Add, true, R14, 1);
    a.land(lt_10);
    alu_ri(a.buf(), Alu::Add, false, R13, b'0' as i32);
    mov_mr8(a.buf(), Mem::base(R14, 0), R13);
    alu_ri(a.buf(), Alu::Add, true, R14, 1);
    let epilogue = a.skip_jmp();

    // Fixed-point notation.
    a.land(fixed_mode);
    a.land(fixed_mode2);
    test_rr(a.buf(), true, R13, R13);
    let neg_exp = a.skip_jcc(Cc::S);

    // exp >= 0: whole_digits = exp + 1 (rcx).
    lea(a.buf(), true, RCX, Mem::base(R13, 1));
    alu_rr(a.buf(), Alu::Cmp, true, RCX, R12);
    let has_frac = a.skip_jcc(Cc::B);
    // exp + 1 >= nd: copy all digits, then (exp + 1 - nd) zeros, then ".0" if debug.
    let copy_all = a.here();
    movzx_rm8(a.buf(), RAX, Mem::base(R9, 0));
    mov_mr8(a.buf(), Mem::base(R14, 0), RAX);
    alu_ri(a.buf(), Alu::Add, true, R9, 1);
    alu_ri(a.buf(), Alu::Add, true, R14, 1);
    alu_rr(a.buf(), Alu::Cmp, true, R9, R10);
    a.back_jcc(Cc::B, copy_all);
    alu_rr(a.buf(), Alu::Sub, true, RCX, R12);
    let no_trail = a.skip_jcc(Cc::E);
    let trail_loop = a.here();
    mov_mi8(a.buf(), Mem::base(R14, 0), b'0' as i8);
    alu_ri(a.buf(), Alu::Add, true, R14, 1);
    alu_ri(a.buf(), Alu::Sub, true, RCX, 1);
    a.back_jcc(Cc::NE, trail_loop);
    a.land(no_trail);
    test_rr(a.buf(), true, RDX, RDX);
    let no_dot0 = a.skip_jcc(Cc::E);
    mov_mi16(a.buf(), Mem::base(R14, 0), pack_letters(".0") as i16);
    alu_ri(a.buf(), Alu::Add, true, R14, 2);
    a.land(no_dot0);
    let epilogue2 = a.skip_jmp();

    // 0 <= exp < nd - 1: copy (exp + 1) digits, '.', remaining digits.
    a.land(has_frac);
    alu_rr(a.buf(), Alu::Add, true, RCX, R9); // split ptr = r9 + exp + 1
    let int_copy = a.here();
    movzx_rm8(a.buf(), RAX, Mem::base(R9, 0));
    mov_mr8(a.buf(), Mem::base(R14, 0), RAX);
    alu_ri(a.buf(), Alu::Add, true, R9, 1);
    alu_ri(a.buf(), Alu::Add, true, R14, 1);
    alu_rr(a.buf(), Alu::Cmp, true, R9, RCX);
    a.back_jcc(Cc::B, int_copy);
    mov_mi8(a.buf(), Mem::base(R14, 0), b'.' as i8);
    alu_ri(a.buf(), Alu::Add, true, R14, 1);
    let frac_copy = a.here();
    movzx_rm8(a.buf(), RAX, Mem::base(R9, 0));
    mov_mr8(a.buf(), Mem::base(R14, 0), RAX);
    alu_ri(a.buf(), Alu::Add, true, R9, 1);
    alu_ri(a.buf(), Alu::Add, true, R14, 1);
    alu_rr(a.buf(), Alu::Cmp, true, R9, R10);
    a.back_jcc(Cc::B, frac_copy);
    let epilogue3 = a.skip_jmp();

    // exp < 0: "0.", (-exp - 1) zeros, all digits.
    a.land(neg_exp);
    mov_mi16(a.buf(), Mem::base(R14, 0), pack_letters("0.") as i16);
    alu_ri(a.buf(), Alu::Add, true, R14, 2);
    mov_rr(a.buf(), true, RCX, R13);
    neg(a.buf(), true, RCX);
    alu_ri(a.buf(), Alu::Sub, true, RCX, 1);
    let no_lead = a.skip_jcc(Cc::E);
    let lead_loop = a.here();
    mov_mi8(a.buf(), Mem::base(R14, 0), b'0' as i8);
    alu_ri(a.buf(), Alu::Add, true, R14, 1);
    alu_ri(a.buf(), Alu::Sub, true, RCX, 1);
    a.back_jcc(Cc::NE, lead_loop);
    a.land(no_lead);
    let tail_copy = a.here();
    movzx_rm8(a.buf(), RAX, Mem::base(R9, 0));
    mov_mr8(a.buf(), Mem::base(R14, 0), RAX);
    alu_ri(a.buf(), Alu::Add, true, R9, 1);
    alu_ri(a.buf(), Alu::Add, true, R14, 1);
    alu_rr(a.buf(), Alu::Cmp, true, R9, R10);
    a.back_jcc(Cc::B, tail_copy);

    a.land(epilogue);
    a.land(epilogue2);
    a.land(epilogue3);
    mov_rr(a.buf(), true, RAX, R14);
    alu_rr(a.buf(), Alu::Sub, true, RAX, RDI);
    alu_ri(a.buf(), Alu::Add, true, RSP, 40);
    pop(a.buf(), R15);
    pop(a.buf(), R14);
    pop(a.buf(), R13);
    pop(a.buf(), R12);
    pop(a.buf(), RBX);
    pop(a.buf(), RBP);
    ret(a.buf());
}
