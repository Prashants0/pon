//! The routines of `pon_ir::Runtime`, written with the encoders of `enc`.
//! Their registers are documented in lib.rs.
use crate::enc::*;
use crate::{FORMAT_DEBUG, FORMAT_F32, FORMAT_F64, FORMAT_FIXED, FORMAT_I32, FORMAT_UNSIGNED, TRAP_MESSAGES, END_OF_REPORT};
use pon_ir::*;
use std::sync::Arc;

/// With `report`, a panic also writes its message, and `END_OF_REPORT`, to that descriptor.
pub fn all_for(platform: Platform, report: Option<u32>) -> Vec<(Runtime, CompiledFn)> {
    let linux = platform.os() == Os::Linux;
    let mut all = vec![
        (Runtime::Start, start(linux)),
        (Runtime::StartIo, start_io(linux)),
        (Runtime::Panic, panic(linux, report)),
        (Runtime::PanicBounds, panic_bounds(linux, report)),
        (Runtime::PrintBytes, print_bytes()),
        (Runtime::PrintError, print_error(linux)),
        (Runtime::Abort, abort()),
        (Runtime::PrintF64, print_float(FORMAT_F64)),
        (Runtime::PrintF32, print_float(FORMAT_F32)),
        (Runtime::PanicBytes, panic_bytes(linux, report)),
        (Runtime::FormatF64, format(linux)),
        (Runtime::FormatInt, format_int()),
    ];
    all.push((Runtime::FindSite, find_site()));
    all.push((Runtime::FindCaller, find_caller()));
    if cleanup() { all.extend([(Runtime::Unwind, unwind()), (Runtime::Attempt, attempt()), (Runtime::Block, block())]) }
    if threads() { all.push((Runtime::End, end())) }
    all
}

#[derive(Default)]
pub(crate) struct Asm(pub(crate) CompiledFn);
impl Asm {
    pub(crate) fn put(&mut self, words: &[u32]) { self.0.code.arm64_mut().extend_from_slice(words) }
    pub(crate) fn here(&self) -> u32 { self.0.code.arm64().len() as u32 }
    pub(crate) fn call(&mut self, target: Target) {
        self.0.relocs.push(Reloc { at: self.here(), kind: RelocKind::Branch26, target });
        self.put(&[BL]);
    }
    /// Go on there for good.
    pub(crate) fn branch(&mut self, target: Target) {
        self.0.relocs.push(Reloc { at: self.here(), kind: RelocKind::Branch26, target });
        self.put(&[B]);
    }
    pub(crate) fn import(&mut self, i: Import) { self.call(Target::Import(i)) }
    pub(crate) fn address(&mut self, reg: u32, target: Target) {
        let at = self.here();
        self.0.relocs.push(Reloc { at, kind: RelocKind::Page21, target });
        self.0.relocs.push(Reloc { at: at + 1, kind: RelocKind::PageOff12, target });
        self.put(&[adrp(reg), add_imm(true, reg, reg, 0)]);
    }
    pub(crate) fn text(&mut self, reg: u32, text: &str) {
        self.0.strs.push(text.as_bytes().to_vec());
        self.address(reg, Target::Str(self.0.strs.len() as u32 - 1));
    }
    fn table(&mut self, reg: u32, bytes: Vec<u8>) {
        self.0.tables.push(Arc::new(Table { writable: vec![], bytes, links: vec![], funcs: vec![] }));
        self.address(reg, Target::Table(self.0.tables.len() as u32 - 1));
    }
    /// A branch forward; `land` says where to.
    pub(crate) fn skip(&mut self, word: u32) -> u32 {
        self.put(&[word]);
        self.here() - 1
    }
    pub(crate) fn land(&mut self, from: u32) {
        let here = self.here();
        crate::patch(self.0.code.arm64_mut(), from, here);
    }
    pub(crate) fn back(&mut self, word: u32, to: u32) {
        let at = self.skip(word);
        crate::patch(self.0.code.arm64_mut(), at, to);
    }
}

// A closed standard descriptor must not be reused for a user's file or pipe.
// __fcntl and __open are Darwin's fixed-argument entries (plain fcntl/open on Linux AAPCS64).
// Before main no other thread can take the lowest free descriptor between the two calls.
fn start_io(linux: bool) -> CompiledFn {
    let mut a = Asm::default();
    if linux {
        // Preserve argv (`x1` from `__libc_start_main` or `image::Image`) across C calls for `Start`.
        a.put(&[stp_pre(FP, LR, SP, -32), add_imm(true, FP, SP, 0), str_x(1, SP, 2)]);
    } else {
        a.put(&[stp_pre(FP, LR, SP, -16), add_imm(true, FP, SP, 0)]);
    }
    for fd in 0..3 {
        a.put(&[movz(false, 0, fd, 0), movz(false, 1, 1, 0), movz(true, 2, 0, 0)]); // F_GETFD
        a.import(Import::C(CFn::Fcntl));
        a.put(&[subs_imm(false, ZR, 0, 0)]);
        let present = a.skip(b_cond(GE));
        a.text(0, "/dev/null");
        a.put(&[movz(false, 1, 2, 0), movz(false, 2, 0, 0)]); // O_RDWR
        a.import(Import::C(CFn::Open));
        a.put(&[subs_imm(false, ZR, 0, fd)]);
        let filled = a.skip(b_cond(EQ));
        a.put(&[movz(false, 0, 126, 0)]);
        a.import(Import::Exit);
        a.land(filled);
        a.land(present);
    }
    // Match the amount Rust reads ahead before handing stdin to a child.
    if linux {
        // glibc ignores `size` in `setvbuf(fp, NULL, _IOFBF, size)`; pass an explicit 8 KiB buffer.
        a.put(&[movz(true, 0, 8192, 0)]);
        a.import(Import::C(CFn::Malloc));
        a.put(&[str_x(0, SP, 3)]);
        a.import(Import::C(CFn::Stdin));
        a.put(&[ldr_x(0, 0, 0), ldr_x(1, SP, 3), movz(false, 2, 0, 0), movz(true, 3, 8192, 0)]);
        a.import(Import::Setvbuf);
    } else {
        a.import(Import::C(CFn::Stdin));
        a.put(&[ldr_x(0, 0, 0), movz(true, 1, 0, 0), movz(false, 2, 0, 0), movz(true, 3, 8192, 0)]);
        a.import(Import::Setvbuf);
    }
    if linux {
        a.put(&[ldr_x(1, SP, 2), ldp_post(FP, LR, SP, 32)]);
    } else {
        a.put(&[ldp_post(FP, LR, SP, 16)]);
    }
    a.branch(Target::Runtime(Runtime::Start));
    a.0
}

fn start(linux: bool) -> CompiledFn {
    let mut a = Asm::default();
    a.put(&[stp_pre(FP, LR, SP, -16), add_imm(true, FP, SP, 0)]);
    if linux {
        // Save argv (`x1` from `__libc_start_main` or `image::Image`) into `Target::Argv`.
        a.address(16, Target::Argv);
        a.put(&[str_x(1, 16, 0)]);
    }
    // signal(SIGPIPE, SIG_IGN)
    a.put(&[movz(false, 0, 13, 0), movz(true, 1, 1, 0)]);
    a.import(Import::C(CFn::Signal));
    // setvbuf(stdout, NULL, _IOLBF, 0)
    a.import(Import::C(CFn::Stdout));
    a.put(&[ldr_x(0, 0, 0), movz(true, 1, 0, 0), movz(false, 2, 1, 0), movz(true, 3, 0, 0)]);
    a.import(Import::Setvbuf);
    a.call(Target::Main);
    a.put(&[movz(false, 0, 0, 0)]);
    if threads() { a.branch(Target::Runtime(Runtime::End)) } else { a.put(&[ldp_post(FP, LR, SP, 16), RET]) }
    a.0
}

/// See `Runtime::End`. In the block of the main thread, word 7 is what lets go of the values of the thread that ends the program,
/// which may wait for others that end it, and word 9 is 1 as soon as one of them only has to write what is left: the others wait then.
fn end() -> CompiledFn {
    let mut a = Asm::default();
    a.put(&[stp_pre(FP, LR, SP, -16), add_imm(true, FP, SP, 0), mov(19, 0)]);
    a.address(20, Target::Panicking);
    a.put(&[ldr_x(8, 20, 7)]);
    let none = a.skip(cbz(true, 8));
    a.put(&[BLR | 8 << 5]);
    a.land(none);
    a.put(&[add_imm(true, 0, 20, 72), movz(true, 1, 0, 0), movz(true, 2, 1, 0)]);
    crate::atomic::emit(a.0.code.arm64_mut(), false, AtomicOp::CompareExchange, Ty::Usize, 4, 4);
    let first = a.skip(cbz(true, 0));
    let wait = a.here();
    a.put(&[movz(true, 0, 0, 0), movz(false, 1, 0, 0), movn(false, 2, 0, 0)]);
    a.import(Import::C(CFn::Poll));
    a.back(B, wait);
    a.land(first);
    a.import(Import::C(CFn::Stdout));
    a.put(&[ldr_x(20, 0, 0), mov(0, 20)]);
    a.import(Import::C(CFn::TryLock));
    let taken = a.skip(cbnz(false, 0));
    a.put(&[mov(0, 20)]);
    a.import(Import::C(CFn::Flush));
    a.land(taken);
    a.put(&[mov(0, 19)]);
    a.import(Import::C(CFn::RawExit));
    a.put(&[brk(1)]);
    a.0
}

fn abort() -> CompiledFn {
    let mut a = Asm::default();
    a.put(&[stp_pre(FP, LR, SP, -16), add_imm(true, FP, SP, 0)]);
    // signal(SIGABRT, SIG_DFL)
    a.put(&[movz(false, 0, 6, 0), movz(true, 1, 0, 0)]);
    a.import(Import::C(CFn::Signal));
    // kill(getpid(), SIGABRT): end with signal 6 without libc::abort flushing C stdout.
    a.import(Import::C(CFn::Getpid));
    a.put(&[movz(false, 1, 6, 0)]);
    a.import(Import::C(CFn::Kill));
    a.import(Import::C(CFn::Abort));
    a.put(&[brk(1)]);
    a.0
}

/// Room for four arguments of dprintf; the position goes to the first three.
fn panic_frame(a: &mut Asm) {
    a.put(&[stp_pre(FP, LR, SP, -16), add_imm(true, FP, SP, 0), sub_imm(true, SP, SP, 48)]);
    if cleanup() {
        a.put(&[sub_imm(true, SP, SP, 32), stp(19, 20, SP, 48), stp(21, 22, SP, 64)]);
    }
    // Without a column it is a panic in the library, for which there is no place in the program.
    a.put(&[subs_imm(false, ZR, 2, 0)]);
    let library = a.skip(b_cond(EQ));
    let own = a.skip(b_cond(GE));
    // `find_caller` found it: the upper half of x1 says where that function has its line and file.
    a.address(3, Target::UnwindTable);
    a.put(&[ldr_w(6, 3, 0), shifted(SUB, true, 3, 3, 6, LSL, 0), shifted(ADD, true, 3, 3, 1, LSR, 32),
        logic_imm(AND, false, 2, 2, bitmask(0x7fff_ffff, false).unwrap())]);
    a.land(own);
    a.put(&[ldr_w(6, 3, 1), add_reg(true, 6, 3, 6), ldr_w(3, 3, 0), add_reg(false, 1, 1, 3)]);
    let done = a.skip(B);
    a.land(library);
    a.put(&[movz(false, 1, 1, 0)]);
    a.text(6, "library/pon");
    a.land(done);
    a.put(&[str_x(6, SP, 0), str_x(1, SP, 1), str_x(2, SP, 2)]);
}

fn print(a: &mut Asm, fd: u32, format: &str) {
    a.text(1, format);
    a.put(&[movz(false, 0, fd, 0)]);
    a.import(Import::Dprintf);
}

fn exit(a: &mut Asm) {
    a.put(&[movz(false, 0, 101, 0)]);
    if threads() { return a.branch(Target::Runtime(Runtime::End)) }
    a.import(Import::Exit);
    a.put(&[brk(1)]);
}

// Input x12 is a return PC. Output x10 is the image base, w13 the
// landing offset (0x7fffffff when absent), w14:w15 the line in its function
// and the column (both zero when absent), w11 the offset of that function's place then. Only x9..x15 are touched. See Layout::new.
fn find_site() -> CompiledFn {
    let mut a = Asm::default();
    a.address(9, Target::UnwindTable);
    a.put(&[ldr_w(10, 9, 0), ldr_w(11, 9, 1), shifted(SUB, true, 10, 9, 10, LSL, 0),
        shifted(SUB, true, 12, 12, 10, LSL, 0), mov(14, ZR), mov(15, ZR),
        movn(false, 13, 0x8000, 1), add_imm(true, 9, 9, 8)]);
    let again = a.here();
    let empty = a.skip(cbz(false, 11));
    a.put(&[ldr_w(14, 9, 0), shifted(SUBS, true, ZR, 14, 12, LSL, 0)]);
    let found = a.skip(b_cond(EQ));
    let past = a.skip(b_cond(HI));
    let mut frame = None;
    if cleanup() {
        // Bit zero marks a frame descriptor. Its restore address also
        // bounds the range of return addresses in this function.
        a.put(&[shift_imm(LSL, false, 15, 14, 31)]);
        let exact = a.skip(cbz(false, 15));
        a.put(&[mov(15, ZR), ldr_w(14, 9, 1), shifted(SUBS, true, ZR, 14, 12, LSL, 0)]);
        frame = Some(a.skip(b_cond(HS)));
        a.land(exact);
        a.put(&[ldr_w(14, 9, 1), add_imm(true, 9, 9, 8), shift_imm(LSR, false, 14, 14, 31),
            shifted(ADD, true, 9, 9, 14, LSL, 3), shifted(ADD, true, 9, 9, 14, LSL, 2)]);
    } else { a.put(&[add_imm(true, 9, 9, 16)]) }
    a.put(&[sub_imm(false, 11, 11, 1)]);
    a.back(B, again);
    a.land(empty);
    a.land(past);
    a.put(&[mov(14, ZR), RET]);
    a.land(found);
    if let Some(frame) = frame { a.land(frame) }
    if cleanup() {
        a.put(&[ldr_w(14, 9, 1), shifted(AND, false, 13, 14, 13, LSL, 0), shift_imm(LSR, false, 14, 14, 31)]);
        let none = a.skip(cbz(false, 14));
        a.put(&[ldr_w(14, 9, 2), ldr_w(15, 9, 3), ldr_w(11, 9, 4)]);
        a.land(none);
    } else { a.put(&[ldr_w(14, 9, 1), ldr_w(15, 9, 2), ldr_w(11, 9, 3)]) }
    a.put(&[RET]);
    a.0
}

// x12 is the saved return address and x8 its caller's frame. Advance
// only for a recorded forwarding call. Every such call saves FP and LR.
fn find_caller() -> CompiledFn {
    let mut a = Asm::default();
    a.put(&[mov(16, LR)]);
    let again = a.here();
    a.call(Target::Runtime(Runtime::FindSite));
    a.put(&[adds_imm(false, ZR, 15, 1)]);
    let found = a.skip(b_cond(NE));
    a.put(&[ldr_x(12, 8, 1), ldr_x(8, 8, 0)]);
    a.back(B, again);
    a.land(found);
    a.put(&[shifted(ADD, true, 1, 14, 11, LSL, 32), mov(2, 15)]);
    let missing = a.skip(cbz(false, 2));
    a.put(&[logic_imm(ORR, false, 2, 2, bitmask(0x8000_0000, false).unwrap())]);
    a.land(missing);
    a.put(&[mov(LR, 16), RET]);
    a.0
}

// LR names the call whose frame is now exposed. A cold epilogue restores
// that frame's saved registers and branches back here with the next LR.
fn unwind() -> CompiledFn {
    let mut a = Asm::default();
    if threads() {
        a.put(&[stp_pre(FP, LR, SP, -16)]);
        a.call(Target::Runtime(Runtime::Block));
        a.put(&[mov(9, 0), ldp_post(FP, LR, SP, 16)]);
    } else { a.address(9, Target::Panicking) }
    a.put(&[ldr_x(10, 9, 1), shifted(SUBS, true, ZR, 10, FP, LSL, 0)]);
    let other = a.skip(b_cond(NE));
    print(&mut a, 2, "panic in a destructor during cleanup\nthread caused non-unwinding panic. aborting.\n");
    a.import(Import::C(CFn::Abort));
    a.land(other);
    a.put(&[str_x(FP, 9, 0), mov(17, LR), mov(12, LR)]);
    a.call(Target::Runtime(Runtime::FindSite));
    a.put(&[mov(LR, 17), movn(false, 11, 0x8000, 1), shifted(SUBS, false, ZR, 13, 11, LSL, 0)]);
    let found = a.skip(b_cond(NE));
    print(&mut a, 2, "panic cleanup failed: unknown return address\n");
    a.import(Import::C(CFn::Abort));
    a.land(found);
    let main = a.skip(cbz(true, 13));
    a.put(&[add_reg(true, 13, 10, 13), 0xd61f0000 | 13 << 5]); // br x13
    a.land(main);
    exit(&mut a);
    a.0
}

/// What each thread has for itself, in words: 0 and 1 are explained at `start_unwind`, 2 leads to the last panic that
/// nobody has caught yet (see `record`), 3 to the name of the thread, which ends in NUL, 4 and more belong to the
/// library. For the main thread it is at `Target::Panicking`, and there the last word is the key of the others and 1,
/// if there are any.
fn block() -> CompiledFn {
    let mut a = Asm::default();
    a.address(0, Target::Panicking);
    if threads() {
        a.put(&[ldr_x(1, 0, BLOCK_WORDS as u32 - 1)]);
        let many = a.skip(cbnz(true, 1));
        a.put(&[RET]);
        a.land(many);
        a.put(&[stp_pre(FP, LR, SP, -16), add_imm(true, FP, SP, 0), sub_imm(true, 0, 1, 1)]);
        a.import(Import::C(CFn::KeyGet));
        a.put(&[ldp_post(FP, LR, SP, 16)]);
        let main = a.skip(cbz(true, 0));
        a.put(&[RET]);
        a.land(main);
        a.address(0, Target::Panicking);
    }
    a.put(&[RET]);
    a.0
}

fn attempt() -> CompiledFn {
    let mut a = Asm::default();
    a.put(&[stp_pre(FP, LR, SP, -48), add_imm(true, FP, SP, 0), stp(0, 1, SP, 32)]);
    a.call(Target::Runtime(Runtime::Block));
    a.put(&[ldp(2, 3, 0, 0), stp(2, 3, SP, 16), ldp(9, 0, SP, 32), BLR | 9 << 5]);
    let pc = a.here();
    a.put(&[movz(false, 0, 0, 0), ldp_post(FP, LR, SP, 48), RET]);
    a.0.unwind.push((pc * 4, a.here() * 4));
    a.call(Target::Runtime(Runtime::Block));
    a.put(&[ldp(2, 3, SP, 16), stp(2, 3, 0, 0), movz(false, 0, 1, 0), ldp_post(FP, LR, SP, 48), RET]);
    a.0
}

/// Before a message, if there can be threads: `thread 'name' (number) `. Others wait with theirs until this one is done.
/// Rust leaves that out of the message of a panic while the one of another is made, and ends the program after it.
fn begin_message(a: &mut Asm, linux: bool) {
    if !threads() { return }
    // Linux passes dprintf varargs in registers, Darwin on the stack.
    if linux { a.put(&[sub_imm(true, SP, SP, 48), stp(2, 3, SP, 0), stp(4, 5, SP, 16), str_x(6, SP, 4)]) }
    a.import(Import::C(CFn::Stderr));
    a.put(&[ldr_x(0, 0, 0)]);
    a.import(Import::C(CFn::Flock));
    a.call(Target::Runtime(Runtime::Block));
    a.put(&[sub_imm(true, SP, SP, 32), ldr_x(3, 0, 10)]);
    let inner = a.skip(cbnz(true, 3));
    a.put(&[ldr_x(3, 0, 3)]);
    let named = a.skip(cbnz(true, 3));
    a.address(4, Target::Panicking);
    a.text(3, "<unnamed>");
    a.text(5, "main");
    a.put(&[shifted(SUBS, true, ZR, 0, 4, LSL, 0), csel(true, 3, 5, 3, EQ)]);
    a.land(named);
    if linux {
        a.put(&[str_x(3, SP, 0), movz(true, 0, 178, 0)]); // SYS_gettid
        a.import(Import::C(CFn::Syscall));
        a.put(&[mov(3, 0), ldr_x(2, SP, 0)]);
    } else {
        a.put(&[str_x(3, SP, 0), movz(true, 0, 0, 0), add_imm(true, 1, SP, 8)]);
        a.import(Import::C(CFn::ThreadNumber));
    }
    print(a, 2, "\nthread '%s' (%llu) ");
    a.land(inner);
    a.put(&[add_imm(true, SP, SP, 32)]);
    if linux { a.put(&[ldp(2, 3, SP, 0), ldp(4, 5, SP, 16), ldr_x(6, SP, 4), add_imm(true, SP, SP, 48)]) }
}
fn end_message(a: &mut Asm) {
    if !threads() { return }
    a.import(Import::C(CFn::Stderr));
    a.put(&[ldr_x(0, 0, 0)]);
    a.import(Import::C(CFn::Funlock));
}
/// What a panic says, for those who catch it, in five words: the panic before it, a kind, two words, and the column of
/// its place. With kind 0 they are a text that lasts and ends in NUL. With 1 they are a copy, and its length. With 2
/// they are an index and a length. With 3 they are a `Box<dyn Any + Send>`. With 4 they are a
/// text that lasts and its length. The words are in x19 and x20 before.
fn record(a: &mut Asm, kind: u32) {
    if !threads() { return }
    let mut lasts = None;
    if kind == 1 {
        // See `pon_ir::LASTS`.
        a.put(&[ldr_x(9, SP, 3), movz(true, 22, 4, 0), subs_imm(true, ZR, 9, 0)]);
        lasts = Some(a.skip(b_cond(LT)));
        a.put(&[movz(true, 22, 1, 0), add_imm(true, 0, 20, 1)]);
        a.import(Import::C(CFn::Malloc));
        a.put(&[mov(21, 0), mov(1, 19), mov(2, 20)]);
        let none = a.skip(cbz(true, 0));
        a.import(Import::C(CFn::Memcpy));
        a.land(none);
        a.put(&[mov(19, 21)]);
    }
    if let Some(lasts) = lasts { a.land(lasts) }
    a.put(&[movz(false, 0, 40, 0)]);
    a.import(Import::C(CFn::Malloc));
    a.put(&[if kind == 1 { mov(9, 22) } else { movz(true, 9, kind, 0) }, str_x(9, 0, 1), stp(19, 20, 0, 16), ldr_x(9, SP, 2), str_x(9, 0, 4), mov(19, 0)]);
    link_record(a);
}
/// The record at x19 is the last one now.
fn link_record(a: &mut Asm) {
    a.call(Target::Runtime(Runtime::Block));
    a.put(&[ldr_x(9, 0, 2), str_x(9, 19, 0), str_x(19, 0, 2)]);
}

fn propagate(a: &mut Asm) {
    if !cleanup() { return exit(a) }
    start_unwind(a);
    a.put(&[ldp(19, 20, SP, 48), ldp(21, 22, SP, 64), add_imm(true, SP, SP, 80), ldp_post(FP, LR, SP, 16)]);
    a.branch(Target::Runtime(Runtime::Unwind));
}

/// The block of this thread in x9.
fn panic_state(a: &mut Asm) {
    if threads() {
        a.call(Target::Runtime(Runtime::Block));
        a.put(&[mov(9, 0)]);
    } else { a.address(9, Target::Panicking) }
}
/// Print where a panic is and what `format` says of the values. Within the message of another panic Rust leaves that out.
fn print_values(a: &mut Asm, format: &str) {
    if !cleanup() { return print(a, 2, &format!("{AT}{format}")) }
    a.put(&[stp_pre(2, 3, SP, -48), stp(4, 5, SP, 16), str_x(6, SP, 4)]);
    panic_state(a);
    a.put(&[ldr_x(9, 9, 10), ldp(4, 5, SP, 16), ldr_x(6, SP, 4), ldp_post(2, 3, SP, 48)]);
    a.text(1, &format!("{AT}{format}"));
    a.text(10, &format!("{AT}\n"));
    a.put(&[subs_imm(true, ZR, 9, 0), csel(true, 1, 1, 10, EQ), movz(false, 0, 2, 0)]);
    a.import(Import::Dprintf);
}
const AT: &str = "panicked at %s:%u:%u:\n";

// The first word says which frame is cleaned up, if any, and the second
// which one was when the last panic began: a `drop` that it has called may
// clean up after itself, but if the panic gets there, the program aborts.
fn start_unwind(a: &mut Asm) {
    panic_state(a);
    a.put(&[ldr_x(10, 9, 10)]);
    let first = a.skip(cbz(true, 10));
    print(a, 2, "thread panicked while processing panic. aborting.\n");
    a.import(Import::C(CFn::Abort));
    a.land(first);
    a.put(&[ldr_x(10, 9, 0), str_x(10, 9, 1), movz(true, 10, 1, 0), str_x(10, 9, 0)]);
}

/// Linux AAPCS64 panic prologue, matching `propagate`'s stack layout when `cleanup()` is enabled.
fn panic_frame_linux(a: &mut Asm) {
    a.put(&[stp_pre(FP, LR, SP, -16), add_imm(true, FP, SP, 0)]);
    if cleanup() {
        a.put(&[sub_imm(true, SP, SP, 80), stp(19, 20, SP, 48), stp(21, 22, SP, 64)]);
    }
}

/// Linux AAPCS64 panic location setup: from (x1=line|(place<<32), w2=col, x3=&fn_line),
/// fills x2=file_name, w3=line, w4=col without clobbering x0, x5, x6, or x19..x22.
fn panic_loc_linux(a: &mut Asm) {
    a.put(&[mov_w(4, 2), subs_imm(false, ZR, 4, 0)]);
    let library = a.skip(b_cond(EQ));
    let own = a.skip(b_cond(GE));
    // `find_caller` found it: upper half of x1 is the place offset from image base.
    a.address(3, Target::UnwindTable);
    a.put(&[
        ldr_w(7, 3, 0),
        shifted(SUB, true, 3, 3, 7, LSL, 0),
        shifted(ADD, true, 3, 3, 1, LSR, 32),
        logic_imm(AND, false, 4, 4, bitmask(0x7fff_ffff, false).unwrap()),
    ]);
    a.land(own);
    a.put(&[ldr_w(2, 3, 1), add_reg(true, 2, 3, 2), ldr_w(7, 3, 0), add_reg(false, 1, 1, 7)]);
    let done = a.skip(B);
    a.land(library);
    a.put(&[movz(false, 1, 1, 0)]);
    a.text(2, "library/pon");
    a.land(done);
    a.put(&[mov_w(3, 1)]);
    if threads() { a.put(&[str_x(4, SP, 2)]) }
}

fn panic(linux: bool, report: Option<u32>) -> CompiledFn {
    let mut a = Asm::default();
    if linux {
        panic_frame_linux(&mut a);
        // x0=msg/trap, w1=line, w2=col, x3=&fn_line -> dprintf(x0=2, x1=fmt, x2=file, x3=line, x4=col, x5=msg)
        panic_loc_linux(&mut a);
        a.put(&[mov(5, 0)]);
        for (n, text) in TRAP_MESSAGES.iter().enumerate() {
            a.text(6, text);
            a.put(&[subs_imm(true, ZR, 0, n as u32), csel(true, 5, 6, 5, EQ)]);
        }
        a.put(&[mov(19, 5)]);
        begin_message(&mut a, linux);
        print(&mut a, 2, "panicked at %s:%u:%u:\n%s\n");
        end_message(&mut a);
        if let Some(fd) = report {
            a.put(&[mov(2, 19)]);
            print(&mut a, fd, &format!("%s{END_OF_REPORT}"));
        }
        record(&mut a, 0);
        propagate(&mut a);
        return a.0;
    }
    panic_frame(&mut a);
    // x4 = message: x0 itself, or the text for a trap number.
    a.put(&[mov(4, 0)]);
    for (n, text) in TRAP_MESSAGES.iter().enumerate() {
        a.text(5, text);
        a.put(&[subs_imm(true, ZR, 0, n as u32), csel(true, 4, 5, 4, EQ)]);
    }
    // Never returns, so x19 needs no saving, here and below.
    a.put(&[str_x(4, SP, 3), mov(19, 4)]);
    begin_message(&mut a, linux);
    print(&mut a, 2, "panicked at %s:%u:%u:\n%s\n");
    end_message(&mut a);
    if let Some(fd) = report {
        a.put(&[str_x(19, SP, 0)]);
        print(&mut a, fd, &format!("%s{END_OF_REPORT}"));
    }
    record(&mut a, 0);
    propagate(&mut a);
    a.0
}

fn panic_bounds(linux: bool, report: Option<u32>) -> CompiledFn {
    let mut a = Asm::default();
    if linux {
        panic_frame_linux(&mut a);
        // x0=index, w1=line, w2=col, x3=&fn_line, x4=len -> dprintf(2, fmt, file, line, col, len, index)
        a.put(&[mov(6, 0), mov(5, 4), mov(19, 4), mov(20, 0)]);
        panic_loc_linux(&mut a);
        begin_message(&mut a, linux);
        print_values(&mut a, "index out of bounds: the len is %llu but the index is %llu\n");
        end_message(&mut a);
        if let Some(fd) = report {
            a.put(&[mov(2, 19), mov(3, 20)]);
            print(&mut a, fd, &format!("index out of bounds: the len is %llu but the index is %llu{END_OF_REPORT}"));
        }
        record(&mut a, 2);
        propagate(&mut a);
        return a.0;
    }
    panic_frame(&mut a);
    a.put(&[str_x(4, SP, 3), str_x(0, SP, 4), mov(19, 4), mov(20, 0)]);
    begin_message(&mut a, linux);
    print_values(&mut a, "index out of bounds: the len is %llu but the index is %llu\n");
    end_message(&mut a);
    if let Some(fd) = report {
        a.put(&[str_x(19, SP, 0), str_x(20, SP, 1)]);
        print(&mut a, fd, &format!("index out of bounds: the len is %llu but the index is %llu{END_OF_REPORT}"));
    }
    record(&mut a, 2);
    propagate(&mut a);
    a.0
}

fn panic_bytes(linux: bool, report: Option<u32>) -> CompiledFn {
    let mut a = Asm::default();
    if linux { panic_frame_linux(&mut a) } else { panic_frame(&mut a) }
    a.put(&[mov(19, 4), mov(20, 5)]);
    if linux { panic_loc_linux(&mut a) }
    // Without a length it is no message, but a panic that somebody caught and goes on with: see `record`.
    let again = threads().then(|| { a.put(&[adds_imm(true, ZR, 20, 1)]); a.skip(b_cond(EQ)) });
    if cleanup() { a.put(&[str_x(20, SP, 3), logic_imm(AND, true, 20, 20, bitmask(!pon_ir::LASTS, true).unwrap())]) }
    begin_message(&mut a, linux);
    print(&mut a, 2, "panicked at %s:%u:%u:\n");
    if cleanup() {
        // Within the message of another panic Rust shows only what was a text before.
        panic_state(&mut a);
        a.put(&[ldr_x(9, 9, 10), ldr_x(10, SP, 3)]);
        let first = a.skip(cbz(true, 9));
        a.put(&[subs_imm(true, ZR, 10, 0), csel(true, 20, 20, ZR, LT)]);
        a.land(first);
    }
    write_line(&mut a, 2, "\n");
    if let Some(fd) = report { write_line(&mut a, fd, END_OF_REPORT) }
    end_message(&mut a);
    record(&mut a, 1);
    propagate(&mut a);
    if let Some(again) = again {
        a.land(again);
        link_record(&mut a);
        propagate(&mut a);
    }
    a.0
}
/// Write the x20 bytes at x19, and `end`.
fn write_line(a: &mut Asm, fd: u32, end: &str) {
    const AT: u32 = 21;
    const LEN: u32 = 22;
    a.put(&[mov(AT, 19), mov(LEN, 20)]);
    // The message may contain NUL, and be longer than one write takes.
    let again = a.here();
    let done = a.skip(cbz(true, LEN));
    a.put(&[
        movz(true, 2, 0x4000, 1),
        shifted(SUBS, true, ZR, LEN, 2, LSL, 0),
        csel(true, 2, LEN, 2, LO),
        mov(1, AT),
        movz(false, 0, fd, 0),
    ]);
    a.import(Import::C(CFn::Write));
    a.put(&[subs_imm(true, ZR, 0, 0)]);
    let failed = a.skip(b_cond(LE));
    a.put(&[add_reg(true, AT, AT, 0), shifted(SUB, true, LEN, LEN, 0, LSL, 0)]);
    a.back(B, again);
    a.land(done);
    a.land(failed);
    a.text(1, end);
    a.put(&[movz(false, 0, fd, 0), movz(true, 2, end.len() as u32, 0)]);
    a.import(Import::C(CFn::Write));
}

fn print_bytes() -> CompiledFn {
    let mut a = Asm::default();
    a.put(&[stp_pre(FP, LR, SP, -32), add_imm(true, FP, SP, 0), str_x(2, SP, 2)]);
    a.import(Import::C(CFn::Stdout));
    a.put(&[ldr_x(3, 0, 0), mov(0, 1), movz(true, 1, 1, 0)]);
    a.import(Import::C(CFn::Fwrite));
    a.put(&[ldr_x(2, SP, 2), shifted(SUBS, true, ZR, 0, 2, 0, 0)]);
    let ok = a.skip(b_cond(EQ));
    a.call(Target::Runtime(Runtime::PrintError));
    let pc = a.here();
    a.land(ok);
    a.put(&[ldp_post(FP, LR, SP, 32), RET]);
    if cleanup() {
        a.0.unwind.push((pc * 4, a.here() * 4));
        a.put(&[ldp_post(FP, LR, SP, 32)]);
        a.branch(Target::Runtime(Runtime::Unwind));
    }
    a.0
}

fn print_error(linux: bool) -> CompiledFn {
    let mut a = Asm::default();
    a.put(&[stp_pre(FP, LR, SP, -16), add_imm(true, FP, SP, 0)]);
    a.import(Import::C(CFn::Errno));
    a.put(&[ldr_w(0, 0, 0), cmp(0, 9)]);
    let closed = a.skip(b_cond(EQ));
    // Keep the message alongside the varargs until dprintf returns.
    a.put(&[sub_imm(true, SP, SP, 1040), str_x(0, SP, 1), add_imm(true, 1, SP, 16),
        str_x(1, SP, 0), str_x(ZR, SP, 2), movz(true, 2, 1024, 0)]);
    a.import(Import::C(CFn::StrerrorR));
    begin_message(&mut a, linux);
    if linux { a.put(&[ldr_x(2, SP, 0), ldr_w(3, SP, 2)]) }
    print(&mut a, 2, "failed printing to stdout: %s (os error %d)\n");
    end_message(&mut a);
    if threads() {
        a.put(&[stp_pre(19, 20, SP, -16)]);
        a.text(19, "failed printing to stdout");
        record(&mut a, 0);
        a.put(&[ldp_post(19, 20, SP, 16)]);
    }
    if cleanup() {
        start_unwind(&mut a);
        a.put(&[add_imm(true, SP, SP, 1040), ldp_post(FP, LR, SP, 16)]);
        a.branch(Target::Runtime(Runtime::Unwind));
    } else { exit(&mut a) }
    a.land(closed);
    a.put(&[ldp_post(FP, LR, SP, 16), RET]);
    a.0
}

fn print_float(mode: u32) -> CompiledFn {
    let mut a = Asm::default();
    a.put(&[stp_pre(FP, LR, SP, -16), add_imm(true, FP, SP, 0), sub_imm(true, SP, SP, FORMAT_ROOM)]);
    a.put(&[add_imm(true, 0, SP, 0), movz(false, 2, mode, 0)]);
    a.call(Target::Runtime(Runtime::FormatF64));
    a.put(&[mov(2, 0), add_imm(true, 1, SP, 0)]);
    a.call(Target::Runtime(Runtime::PrintBytes));
    let pc = a.here();
    a.put(&[add_imm(true, SP, SP, FORMAT_ROOM), ldp_post(FP, LR, SP, 16), RET]);
    if cleanup() {
        a.0.unwind.push((pc * 4, a.here() * 4));
        a.put(&[add_imm(true, SP, SP, FORMAT_ROOM), ldp_post(FP, LR, SP, 16)]);
        a.branch(Target::Runtime(Runtime::Unwind));
    }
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
    mov_imm(a.0.code.arm64_mut(), reg, text.bytes().rev().fold(0, |v, c| v << 8 | c as u64));
}

/// `Runtime::FormatInt`: `Inst::Format` for integers and `bool`.
/// Kept separate from `FormatF64` so binaries that format no floats omit the
/// Schubfach code and its 672-byte power-of-10 table.
fn format_int() -> CompiledFn {
    let mut a = Asm::default();
    // x3 will say whether there is a minus sign. It is 0 here for FORMAT_UNSIGNED.
    a.put(&[subs_imm(false, 3, 2, FORMAT_UNSIGNED)]);
    let unsigned = a.skip(b_cond(EQ));
    a.put(&[subs_imm(false, ZR, 2, FORMAT_I32)]);
    let boolean = a.skip(b_cond(HI));
    let i64 = a.skip(b_cond(LO));
    a.put(&[sxtw(1, 1)]);
    a.land(i64);
    a.put(&[shift_imm(LSR, true, 3, 1, 63), cmp(1, 0), csneg(true, 1, 1, 1, GE)]);

    a.land(unsigned);
    write_digits(&mut a);

    a.land(boolean);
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
    a.0
}

/// `Runtime::FormatF64`: `Inst::Format` for `f64`/`f32` and `Inst::FormatFixed`.
/// Whole decimals below 2^53 and shortest decimals need no frame.
fn format(linux: bool) -> CompiledFn {
    let mut a = Asm::default();
    a.put(&[subs_imm(false, ZR, 2, FORMAT_FIXED)]);
    let fixed = a.skip(b_cond(HS));

    a.put(&[subs_imm(false, ZR, 2, FORMAT_F32)]);
    let decimal_f32 = a.skip(b_cond(HS));
    a.put(&[
        // Whole f64, and below 2^53?
        cvt_from_f(true, true, 1, 0, 0),
        cvt_to_f(true, true, 1, 1),
        fmov_xd(4, 0),
        shift_imm(LSR, true, 3, 4, 63),
        fcmp(0, 1),
    ]);
    let not_whole = a.skip(b_cond(NE));
    a.put(&[cmp(1, 0), csneg(true, 1, 1, 1, GE), shift_imm(LSR, true, 9, 1, 53)]);
    let large_whole = a.skip(cbnz(true, 9));
    let zero_digits = a.here();
    write_digits(&mut a);

    a.land(not_whole);
    a.land(large_whole);
    let finite = unless_finite(&mut a);
    // Unpack f64 (c -> x5, q -> x6, lower_b -> x7), x2 = debug (0/1).
    a.put(&[
        mov_w(2, 2),
        logic_imm(AND, true, 5, 4, bitmask(0x000F_FFFF_FFFF_FFFF, true).unwrap()),
    ]);
    let f64_sub = a.skip(cbz(true, 9));
    a.put(&[
        cmp(5, 0),
        cset(7, EQ),
        cmp(9, 1),
        csel(true, 7, 7, ZR, HI),
        logic_imm(ORR, true, 5, 5, bitmask(1u64 << 52, true).unwrap()),
        sub_imm(true, 6, 9, 1075),
    ]);
    let to_schubfach_1 = a.skip(B);
    a.land(f64_sub);
    a.put(&[movz(true, 7, 0, 0), movn(true, 6, 1073, 0)]);
    let to_schubfach_2 = a.skip(B);

    // f32 path: w2 is FORMAT_F32 (2) or FORMAT_F32_DEBUG (3), s0 has the float.
    a.land(decimal_f32);
    a.put(&[
        logic_imm(AND, false, 2, 2, bitmask(1, false).unwrap()),
        fmov_ws(4, 0),
        shift_imm(LSR, false, 3, 4, 31),
        logic_imm(AND, false, 5, 4, bitmask(0x007F_FFFF, false).unwrap()),
        shift_imm(LSR, false, 9, 4, 23),
        logic_imm(AND, false, 9, 9, bitmask(0xFF, false).unwrap()),
        cmp(9, 0xFF),
    ]);
    let f32_special = a.skip(b_cond(EQ));
    let f32_norm = a.skip(cbnz(true, 9));
    let f32_sub = a.skip(cbnz(true, 5));
    // +-0.0f32 -> write_digits with x1 = 0, x3 = sign, x2 = debug (0/1).
    a.put(&[movz(true, 1, 0, 0)]);
    a.back(B, zero_digits);
    a.land(f32_sub);
    a.put(&[movz(true, 7, 0, 0), movn(true, 6, 148, 0)]);
    let to_schubfach_3 = a.skip(B);
    a.land(f32_norm);
    a.put(&[
        cmp(5, 0),
        cset(7, EQ),
        cmp(9, 1),
        csel(true, 7, 7, ZR, HI),
        logic_imm(ORR, true, 5, 5, bitmask(1u64 << 23, true).unwrap()),
        sub_imm(true, 6, 9, 150),
    ]);

    a.land(to_schubfach_1);
    a.land(to_schubfach_2);
    a.land(to_schubfach_3);
    write_shortest(&mut a);

    a.land(f32_special);
    a.put(&[fcvt_d_s(0, 0), fmov_xd(4, 0)]);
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
    if linux {
        a.put(&[
            stp_pre(FP, LR, SP, -16),
            add_imm(true, FP, SP, 0),
            sub_imm(false, 3, 2, FORMAT_FIXED),
            add_imm(true, 1, 3, FORMAT_ROOM),
        ]);
        a.text(2, "%.*f");
        a.import(Import::Snprintf);
        a.put(&[mov_w(0, 0), ldp_post(FP, LR, SP, 16), RET]);
    } else {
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
    }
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
    mov_imm(a.0.code.arm64_mut(), 10, 0x28F5_C28F_5C28_F5C3);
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
/// of those, the one closest to it (breaking exact ties away from zero, as Rust's
/// `{}` and `{:?}` do). Pure leaf routine: no stack frame and no libc calls.
///
/// Algorithm: Schubfach (Raffaello Giulietti, "The Schubfach way to render doubles",
/// 2020; clean-room implementation) with a 672-byte compressed power-of-10 cache
/// modeled on Dragonbox's compressed cache (Junekey Jeon, Dragonbox, dual-licensed
/// under Apache-2.0 with LLVM-exception / Boost Software License 1.0).
///
/// Table layout (672 bytes, 8-byte aligned):
/// - [0..368):   23 coarse entries `(c0, c1)` = `floor(10^k0 * 2^(127 - floor(k0 * log2(10))))`
///               for `k0 = -308 + 28*q` (`q = 0..23`).
/// - [368..592): 28 exact `u64` powers `5^r` (`r = 0..28`).
/// - [592..672): 640-bit correction mask (1 bit per `idx = neg_k + 308`, `neg_k in -292..=324`)
///               restoring exact `floor(10^neg_k * 2^(126 - floor(neg_k * log2(10)))) + 1`
///               for all 617 exponents.
const POW10_COARSE: [(u64, u64); 23] = [
    (0x6fb92487298e33bd, 0xe61acf033d1a45df), // 10^-308
    (0xd1b3400f8f9cff68, 0xe858ad248f5c22c9), // 10^-280
    (0x465e15a979c1cadc, 0xea9c227723ee8bcb), // 10^-252
    (0xa4f8bf5635246428, 0xece53cec4a314ebd), // 10^-224
    (0x86fb897116c87c34, 0xef340a98172aace4), // 10^-196
    (0xdc44e6c3cb279ac1, 0xf18899b1bc3f8ca1), // 10^-168
    (0x5a89dba3c3efccfa, 0xf3e2f893dec3f126), // 10^-140
    (0x4d4617b5ff4a16d5, 0xf64335bcf065d37d), // 10^-112
    (0x75a44c6397ce912a, 0xf8a95fcf88747d94), // 10^-84
    (0xeed6e2f0f0d56712, 0xfb158592be068d2e), // 10^-56
    (0x8bca9d6e188853fc, 0xfd87b5f28300ca0d), // 10^-28
    (0x0000000000000000, 0x8000000000000000), // 10^0
    (0x4000000000000000, 0x813f3978f8940984), // 10^28
    (0xbff8f10e7a8921a4, 0x82818f1281ed449f), // 10^56
    (0x792667c6da79e0fa, 0x83c7088e1aab65db), // 10^84
    (0x03e2cf6bc604ddb0, 0x850fadc09923329e), // 10^112
    (0x0b8a2392ba45a9b2, 0x865b86925b9bc5c2), // 10^140
    (0x90fb44d2f05d0842, 0x87aa9aff79042286), // 10^168
    (0x441fece3bdf81f03, 0x88fcf317f22241e2), // 10^196
    (0x82bd6b70d99aaa6f, 0x8a5296ffe33cc92f), // 10^224
    (0x1ad089b6c2f7548e, 0x8bab8eefb6409c1a), // 10^252
    (0xdb0b487b6423e1e8, 0x8d07e33455637eb2), // 10^280
    (0x570f09eaa7ea7648, 0x8e679c2f5e44ff8f), // 10^308
];
const POW10_MASK: [u8; 80] = [
    0x00, 0x00, 0x00, 0xc0, 0xa8, 0xe2, 0xb4, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x20, 0x80, 0x42,
    0xa6, 0x04, 0xb6, 0x24, 0xf7, 0x10, 0x48, 0x08, 0x00, 0x00, 0x00, 0x20, 0x10, 0x32, 0x00, 0x80,
    0xdc, 0x08, 0x9a, 0x40, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x20, 0x08,
    0x90, 0x00, 0x01, 0x00, 0x80, 0xcc, 0x0f, 0x62, 0x98, 0x40, 0x02, 0x44, 0xfa, 0xe9, 0xff, 0x20,
    0x00, 0x00, 0x40, 0x16, 0xcc, 0xf4, 0x04, 0x00, 0x06, 0x00, 0x01, 0xe0, 0x42, 0x20, 0x7c, 0x00,
];

pub(crate) fn pow10_table() -> Vec<u8> {
    let mut out = Vec::with_capacity(672);
    for (c0, c1) in POW10_COARSE {
        out.extend_from_slice(&c0.to_le_bytes());
        out.extend_from_slice(&c1.to_le_bytes());
    }
    let mut p = 1u64;
    for _ in 0..28 {
        out.extend_from_slice(&p.to_le_bytes());
        p = p.wrapping_mul(5);
    }
    out.extend_from_slice(&POW10_MASK);
    debug_assert_eq!(out.len(), 672);
    out
}

fn write_shortest(a: &mut Asm) {
    // Entry: x0 = buf, x2 = debug (0/1), x3 = neg (0/1), x5 = c, x6 = q, x7 = lower_b.
    // 2. Interval endpoints: x1 = odd = 1 - out, x8 = cb, x9 = cbl, x10 = cbr, x11 = k.
    a.put(&[
        logic_imm(AND, true, 1, 5, bitmask(1, true).unwrap()),
        shift_imm(LSL, true, 8, 5, 2),
        add_imm(true, 10, 8, 2),
        sub_imm(true, 9, 8, 2),
        add_reg(true, 9, 9, 7),
    ]);
    mov_imm(a.0.code.arm64_mut(), 12, 1_262_611);
    a.put(&[madd(true, 11, 6, 12, ZR)]);
    mov_imm(a.0.code.arm64_mut(), 12, 524_031);
    a.put(&[
        shifted(SUB, true, 13, 11, 12, LSL, 0),
        cmp(7, 0),
        csel(true, 11, 11, 13, EQ),
        shift_imm(ASR, true, 11, 11, 22),
    ]);

    // 3. h = q + ((neg_k * 1741647) >> 19) + 1; shift cb/cbl/cbr left by h.
    a.put(&[shifted(SUB, true, 4, ZR, 11, LSL, 0)]); // x4 = neg_k = -k
    mov_imm(a.0.code.arm64_mut(), 5, 1_741_647);
    a.put(&[
        madd(true, 7, 4, 5, ZR),
        shift_imm(ASR, true, 7, 7, 19),
        add_reg(true, 7, 7, 6),
        add_imm(true, 7, 7, 1),
        shift_reg(LSL, true, 8, 8, 7),
        shift_reg(LSL, true, 9, 9, 7),
        shift_reg(LSL, true, 10, 10, 7),
        // idx = neg_k + 308; q_idx = (idx * 2341) >> 16; r = idx - 28 * q_idx
        add_imm(true, 4, 4, 308),
        movz(true, 5, 2341, 0),
        madd(true, 6, 4, 5, ZR),
        shift_imm(LSR, true, 6, 6, 16),
        movz(true, 5, 28, 0),
        msub(true, 7, 6, 5, 4),
    ]);

    // Reconstruct exact 127-bit (g1 -> x12, g0 -> x13) from the 672-byte table.
    a.table(14, pow10_table());
    a.put(&[
        shifted(ADD, true, 5, 14, 6, LSL, 4),
        ldr_x(13, 5, 0),
        ldr_x(12, 5, 1),
    ]);
    let mul_pow5 = a.skip(cbnz(true, 7));
    a.put(&[
        shift_imm(LSR, true, 13, 13, 1),
        shifted(ORR, true, 13, 13, 12, LSL, 63),
        shift_imm(LSR, true, 12, 12, 1),
    ]);
    let got_base_g = a.skip(B);

    a.land(mul_pow5);
    a.put(&[
        add_imm(true, 5, 14, 368),
        mem_reg(Mem::int(3, false, true), 5, 5, 7, true),
        madd(true, 15, 13, 5, ZR), // p0
        umulh(16, 13, 5),          // lo_hi
        madd(true, 17, 12, 5, ZR), // hi_lo
        umulh(12, 12, 5),          // hi_hi
        shifted(ADDS, true, 17, 17, 16, LSL, 0), // p1
        adc(true, 12, 12, ZR),                   // p2
        clz(true, 5, 12),
    ]);
    let lz_not_0 = a.skip(cbnz(true, 5));
    a.put(&[
        shift_imm(LSR, true, 13, 17, 1),
        shifted(ORR, true, 13, 13, 12, LSL, 63),
        shift_imm(LSR, true, 12, 12, 1),
    ]);
    let got_base_g2 = a.skip(B);

    a.land(lz_not_0);
    a.put(&[subs_imm(true, 5, 5, 1)]);
    let lz_was_1 = a.skip(b_cond(EQ));
    a.put(&[
        movz(true, 6, 64, 0),
        shifted(SUB, true, 6, 6, 5, LSL, 0),
        shift_reg(LSL, true, 12, 12, 5),
        shift_reg(LSR, true, 7, 17, 6),
        shifted(ORR, true, 12, 12, 7, LSL, 0),
        shift_reg(LSL, true, 13, 17, 5),
        shift_reg(LSR, true, 7, 15, 6),
        shifted(ORR, true, 13, 13, 7, LSL, 0),
    ]);
    let got_base_g3 = a.skip(B);
    a.land(lz_was_1);
    a.put(&[mov(13, 17)]);

    a.land(got_base_g);
    a.land(got_base_g2);
    a.land(got_base_g3);
    a.put(&[
        add_imm(true, 14, 14, 592),
        shift_imm(LSR, true, 5, 4, 3),
        mem_reg(BYTE, 5, 14, 5, false),
        logic_imm(AND, false, 6, 4, bitmask(7, false).unwrap()),
        shift_reg(LSR, false, 5, 5, 6),
        logic_imm(AND, false, 5, 5, bitmask(1, false).unwrap()),
        add_imm(true, 5, 5, 1),
        shifted(ADDS, true, 13, 13, 5, LSL, 0),
        adc(true, 12, 12, ZR),
    ]);

    // 4. rop(g1=x12, g0=x13, cp) on x8 (vb), x9 (vbl), x10 (vbr).
    let one_bit = bitmask(1, true).unwrap();
    for r in [8u32, 9, 10] {
        a.put(&[
            umulh(14, 13, r),
            madd(true, 15, 12, r, ZR),
            umulh(16, 12, r),
            shifted(ADDS, true, 15, 15, 14, LSL, 0),
            adc(true, 16, 16, ZR),
            shift_imm(LSL, true, r, 16, 1),
            shifted(ORR, true, r, r, 15, LSR, 63),
            shifted(SUBS, true, ZR, ZR, 15, LSL, 1),
            logic_imm(ORR, true, 14, r, one_bit),
            csel(true, r, r, 14, EQ),
        ]);
    }

    // 5. Schubfach candidate selection -> (digits: x5, exp_k: x11).
    a.put(&[
        add_reg(true, 9, 9, 1),                // lower = vbl + (1 - out)
        shifted(SUB, true, 10, 10, 1, LSL, 0), // upper = vbr - (1 - out)
        shift_imm(LSR, true, 5, 8, 2),         // s = vb >> 2
        cmp(5, 10),
    ]);
    let try_sw = a.skip(b_cond(LO));
    mov_imm(a.0.code.arm64_mut(), 14, 0xCCCC_CCCC_CCCC_CCCD);
    a.put(&[
        umulh(15, 5, 14),
        shift_imm(LSR, true, 15, 15, 3), // q10 = s / 10
        movz(true, 16, 10, 0),
        madd(true, 12, 15, 16, ZR),      // sp10 = 10 * q10
        add_imm(true, 13, 12, 10),       // tp10 = sp10 + 10
        shifted(SUBS, true, ZR, 9, 12, LSL, 2),
        cset(14, LS),                    // upin = lower <= (sp10 << 2)
        shifted(SUBS, true, ZR, 10, 13, LSL, 2),
        cset(16, HS),                    // wpin = (tp10 << 2) <= upper
        shifted(SUBS, true, ZR, 14, 16, LSL, 0),
    ]);
    let try_sw2 = a.skip(b_cond(EQ));
    a.put(&[
        add_imm(true, 16, 15, 1),
        cmp(14, 0),
        csel(true, 5, 16, 15, EQ),
        add_imm(true, 11, 11, 1),
    ]);
    let got_dec = a.skip(B);

    a.land(try_sw);
    a.land(try_sw2);
    a.put(&[
        add_imm(true, 6, 5, 1), // w = s + 1
        shifted(SUBS, true, ZR, 9, 5, LSL, 2),
        cset(14, LS),           // uin
        shifted(SUBS, true, ZR, 10, 6, LSL, 2),
        cset(16, HS),           // win
        shifted(SUBS, true, ZR, 14, 16, LSL, 0),
    ]);
    let tie = a.skip(b_cond(EQ));
    a.put(&[cmp(14, 0), csel(true, 5, 6, 5, EQ)]);
    let got_dec2 = a.skip(B);

    a.land(tie);
    // Rust breaks exact ties away from zero: pick u iff vb < (u + w) * 2, else w.
    a.put(&[
        add_reg(true, 14, 5, 6),
        shifted(SUBS, true, ZR, 8, 14, LSL, 1),
        csel(true, 5, 5, 6, LO),
    ]);

    // 6. Convert x5 (1..17 digits) to ASCII at [x0 + 335..x0 + 352), drop trailing '0's.
    a.land(got_dec);
    a.land(got_dec2);
    a.put(&[add_imm(true, 6, 0, FORMAT_ROOM), mov(7, 6), movz(true, 15, 10, 0)]);
    mov_imm(a.0.code.arm64_mut(), 14, 0xCCCC_CCCC_CCCC_CCCD);
    let digit_loop = a.here();
    a.put(&[
        umulh(16, 5, 14),
        shift_imm(LSR, true, 16, 16, 3),
        msub(true, 17, 16, 15, 5),
        add_imm(false, 17, 17, b'0' as u32),
        sub_imm(true, 6, 6, 1),
        store(0, 17, 6, 0),
        mov(5, 16),
    ]);
    a.back(cbnz(true, 5), digit_loop);

    let drop_zeros = a.here();
    a.put(&[load_byte(17, 7, -1), cmp(17, b'0' as u32)]);
    let zeros_done = a.skip(b_cond(NE));
    a.put(&[sub_imm(true, 7, 7, 1), add_imm(true, 11, 11, 1)]);
    a.back(B, drop_zeros);
    a.land(zeros_done);

    // x6..x7 = digits (nd = x8 in 1..=17), x9 = scientific exp = k + nd - 1, x10 = write ptr.
    a.put(&[
        shifted(SUB, true, 8, 7, 6, LSL, 0),
        add_reg(true, 9, 11, 8),
        sub_imm(true, 9, 9, 1),
        mov(10, 0),
    ]);
    let pos_sign = a.skip(cbz(true, 3));
    a.put(&[movz(false, 17, b'-' as u32, 0), append(17, 10)]);
    a.land(pos_sign);

    // `{:?}` uses scientific notation unless exp is in -4..=15.
    let fixed_mode = a.skip(cbz(true, 2));
    a.put(&[add_imm(true, 14, 9, 4), cmp(14, 20)]);
    let fixed_mode2 = a.skip(b_cond(LO));

    // Scientific notation: d0 [. d1..dn] e [-] exp
    a.put(&[load_byte(17, 6, 0), append(17, 10), add_imm(true, 6, 6, 1), cmp(8, 1)]);
    let one_digit = a.skip(b_cond(EQ));
    a.put(&[movz(false, 17, b'.' as u32, 0), append(17, 10)]);
    let sci_copy = a.here();
    a.put(&[load_byte(17, 6, 0), add_imm(true, 6, 6, 1), append(17, 10), shifted(SUBS, true, ZR, 6, 7, LSL, 0)]);
    a.back(b_cond(LO), sci_copy);
    a.land(one_digit);
    a.put(&[movz(false, 17, b'e' as u32, 0), append(17, 10), cmp(9, 0)]);
    let exp_pos = a.skip(b_cond(GE));
    a.put(&[movz(false, 17, b'-' as u32, 0), append(17, 10), shifted(SUB, true, 9, ZR, 9, LSL, 0)]);
    a.land(exp_pos);
    // Write 1..3 digits of unsigned exp (x9 in 0..=324).
    a.put(&[cmp(9, 100)]);
    let lt_100 = a.skip(b_cond(LO));
    a.put(&[
        movz(false, 14, 41, 0),
        madd(false, 15, 9, 14, ZR),
        shift_imm(LSR, false, 15, 15, 12), // d2 = exp / 100
        movz(false, 14, 100, 0),
        msub(false, 9, 15, 14, 9),         // exp %= 100
        add_imm(false, 15, 15, b'0' as u32),
        append(15, 10),
    ]);
    let two_digits = a.skip(B);
    a.land(lt_100);
    a.put(&[cmp(9, 10)]);
    let lt_10 = a.skip(b_cond(LO));
    a.land(two_digits);
    a.put(&[
        movz(false, 14, 103, 0),
        madd(false, 15, 9, 14, ZR),
        shift_imm(LSR, false, 15, 15, 10), // d1 = exp / 10
        movz(false, 14, 10, 0),
        msub(false, 9, 15, 14, 9),         // exp %= 10
        add_imm(false, 15, 15, b'0' as u32),
        append(15, 10),
    ]);
    a.land(lt_10);
    a.put(&[
        add_imm(false, 9, 9, b'0' as u32),
        append(9, 10),
        shifted(SUB, true, 0, 10, 0, LSL, 0),
        RET,
    ]);

    // Fixed-point notation.
    a.land(fixed_mode);
    a.land(fixed_mode2);
    a.put(&[cmp(9, 0)]);
    let neg_exp = a.skip(b_cond(LT));

    // exp >= 0: whole_digits = exp + 1 (x14).
    a.put(&[add_imm(true, 14, 9, 1), shifted(SUBS, true, ZR, 14, 8, LSL, 0)]);
    let has_frac = a.skip(b_cond(LO));
    // exp + 1 >= nd: copy all digits, then (exp + 1 - nd) zeros, then ".0" if debug.
    let copy_all = a.here();
    a.put(&[load_byte(17, 6, 0), add_imm(true, 6, 6, 1), append(17, 10), shifted(SUBS, true, ZR, 6, 7, LSL, 0)]);
    a.back(b_cond(LO), copy_all);
    a.put(&[shifted(SUBS, true, 14, 14, 8, LSL, 0), movz(false, 17, b'0' as u32, 0)]);
    let no_trail = a.skip(b_cond(EQ));
    let trail_loop = a.here();
    a.put(&[append(17, 10), subs_imm(true, 14, 14, 1)]);
    a.back(b_cond(NE), trail_loop);
    a.land(no_trail);
    let no_dot0 = a.skip(cbz(true, 2));
    letters(a, 17, ".0");
    a.put(&[store(1, 17, 10, 0), add_imm(true, 10, 10, 2)]);
    a.land(no_dot0);
    a.put(&[shifted(SUB, true, 0, 10, 0, LSL, 0), RET]);

    // 0 <= exp < nd - 1: copy (exp + 1) digits, '.', remaining digits.
    a.land(has_frac);
    a.put(&[add_reg(true, 14, 6, 14)]); // split ptr = x6 + exp + 1
    let int_copy = a.here();
    a.put(&[load_byte(17, 6, 0), add_imm(true, 6, 6, 1), append(17, 10), shifted(SUBS, true, ZR, 6, 14, LSL, 0)]);
    a.back(b_cond(LO), int_copy);
    a.put(&[movz(false, 17, b'.' as u32, 0), append(17, 10)]);
    let frac_copy = a.here();
    a.put(&[load_byte(17, 6, 0), add_imm(true, 6, 6, 1), append(17, 10), shifted(SUBS, true, ZR, 6, 7, LSL, 0)]);
    a.back(b_cond(LO), frac_copy);
    a.put(&[shifted(SUB, true, 0, 10, 0, LSL, 0), RET]);

    // exp < 0: "0.", (-exp - 1) zeros, all digits.
    a.land(neg_exp);
    letters(a, 17, "0.");
    a.put(&[
        store(1, 17, 10, 0),
        add_imm(true, 10, 10, 2),
        shifted(SUB, true, 14, ZR, 9, LSL, 0),
        subs_imm(true, 14, 14, 1),
        movz(false, 17, b'0' as u32, 0),
    ]);
    let no_lead = a.skip(b_cond(EQ));
    let lead_loop = a.here();
    a.put(&[append(17, 10), subs_imm(true, 14, 14, 1)]);
    a.back(b_cond(NE), lead_loop);
    a.land(no_lead);
    let tail_copy = a.here();
    a.put(&[load_byte(17, 6, 0), add_imm(true, 6, 6, 1), append(17, 10), shifted(SUBS, true, ZR, 6, 7, LSL, 0)]);
    a.back(b_cond(LO), tail_copy);
    a.put(&[shifted(SUB, true, 0, 10, 0, LSL, 0), RET]);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exact big-integer `floor(10^neg_k * 2^(126 - e)) + 1` where
    /// `e = floor(neg_k * log2(10))`, matching Giulietti's 127-bit Schubfach table.
    fn exact_pow10(neg_k: i32) -> (u64, u64) {
        fn mul_u32(v: &mut Vec<u32>, m: u32) {
            let mut carry = 0u64;
            for d in v.iter_mut() {
                let p = *d as u64 * m as u64 + carry;
                *d = p as u32;
                carry = p >> 32;
            }
            if carry != 0 { v.push(carry as u32); }
        }
        fn shl(v: &mut Vec<u32>, bits: u32) {
            let words = (bits / 32) as usize;
            let rem = bits % 32;
            if rem != 0 {
                let mut carry = 0u32;
                for d in v.iter_mut() {
                    let next = *d >> (32 - rem);
                    *d = (*d << rem) | carry;
                    carry = next;
                }
                if carry != 0 { v.push(carry); }
            }
            if words != 0 { v.splice(0..0, std::iter::repeat_n(0, words)); }
        }
        fn bit_len(v: &[u32]) -> u32 {
            let mut n = v.len();
            while n > 0 && v[n - 1] == 0 { n -= 1; }
            if n == 0 { 0 } else { (n as u32 - 1) * 32 + (32 - v[n - 1].leading_zeros()) }
        }
        fn cmp_ge(a: &[u32], b: &[u32]) -> bool {
            let al = a.iter().rposition(|&x| x != 0).map_or(0, |i| i + 1);
            let bl = b.iter().rposition(|&x| x != 0).map_or(0, |i| i + 1);
            if al != bl { return al > bl; }
            for i in (0..al).rev() {
                if a[i] != b[i] { return a[i] > b[i]; }
            }
            true
        }
        fn sub_in_place(a: &mut [u32], b: &[u32]) {
            let mut borrow = 0i64;
            for i in 0..a.len() {
                let bv = b.get(i).copied().unwrap_or(0) as i64;
                let diff = a[i] as i64 - bv - borrow;
                if diff < 0 {
                    a[i] = (diff + (1i64 << 32)) as u32;
                    borrow = 1;
                } else {
                    a[i] = diff as u32;
                    borrow = 0;
                }
            }
        }
        fn div_u128(mut num: Vec<u32>, den: Vec<u32>) -> u128 {
            let mut q = 0u128;
            let nb = bit_len(&num);
            let db = bit_len(&den);
            if nb < db { return 0; }
            for shift in (0..=(nb - db)).rev() {
                let mut d = den.clone();
                shl(&mut d, shift);
                if cmp_ge(&num, &d) {
                    sub_in_place(&mut num, &d);
                    q |= 1u128 << shift;
                }
            }
            q
        }
        let e = (((neg_k as i64) * 1_741_647) >> 19) as i32;
        let p5 = neg_k;
        let p2 = neg_k + 126 - e;
        let mut num = vec![1u32];
        let mut den = vec![1u32];
        if p5 > 0 { for _ in 0..p5 { mul_u32(&mut num, 5); } } else { for _ in 0..-p5 { mul_u32(&mut den, 5); } }
        if p2 > 0 { shl(&mut num, p2 as u32); } else { shl(&mut den, (-p2) as u32); }
        let g = div_u128(num, den) + 1;
        ((g >> 64) as u64, g as u64)
    }

    #[test]
    fn compressed_pow10_table_is_exact() {
        let bytes = pow10_table();
        assert_eq!(bytes.len(), 672);
        let coarse = |q: usize| -> (u64, u64) {
            let o = q * 16;
            (u64::from_le_bytes(bytes[o..o + 8].try_into().unwrap()),
             u64::from_le_bytes(bytes[o + 8..o + 16].try_into().unwrap()))
        };
        let pow5 = |r: usize| -> u64 {
            let o = 368 + r * 8;
            u64::from_le_bytes(bytes[o..o + 8].try_into().unwrap())
        };
        for neg_k in -292..=324i32 {
            let idx = (neg_k + 308) as usize;
            let q = (idx * 2341) >> 16;
            let r = idx - 28 * q;
            let (c0, c1) = coarse(q);
            let (mut g1, mut g0) = if r == 0 {
                (c1 >> 1, (c0 >> 1) | (c1 << 63))
            } else {
                let f = pow5(r) as u128;
                let a = (c0 as u128) * f;
                let b = (c1 as u128) * f;
                let p0 = a as u64;
                let (p1, carry) = (b as u64).overflowing_add((a >> 64) as u64);
                let p2 = (b >> 64) as u64 + carry as u64;
                let lz = p2.leading_zeros();
                if lz == 0 {
                    (p2 >> 1, (p1 >> 1) | (p2 << 63))
                } else if lz == 1 {
                    (p2, p1)
                } else {
                    let s = lz - 1;
                    ((p2 << s) | (p1 >> (64 - s)), (p1 << s) | (p0 >> (64 - s)))
                }
            };
            let corr = ((bytes[592 + (idx >> 3)] >> (idx & 7)) & 1) as u64 + 1;
            let (lo, carry) = g0.overflowing_add(corr);
            g0 = lo;
            g1 += carry as u64;
            assert_eq!((g1, g0), exact_pow10(neg_k), "mismatch at neg_k={neg_k}");
        }
    }

    #[test]
    fn format_int_carries_no_tables() {
        let f = format_int();
        assert!(f.tables.is_empty());
        assert!(f.strs.is_empty());
    }
}
