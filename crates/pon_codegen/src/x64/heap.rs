//! The x86-64 allocator of release builds: `Runtime::Malloc`, `Realloc`, `Free` and `Refill`.
//!
//! Direct port of `crate::heap` to System V AMD64:
//! - Blocks of up to 2048 bytes come in 128 size classes, 16 bytes apart, backed by 8 KiB units
//!   carved from a 32 GiB address window mapped in 128 MiB pieces.
//! - State lives at `Target::Heap`, zero-initialized at process start. If `PON_SYSTEM_MALLOC`
//!   is set in the environment, `BASE` is set to `1 << 63` and every call forwards to libc
//!   so `pon_fuzz` and external memory checkers observe every allocation.
//! - Light-call ABI (`X64Regs::LIGHT`): preserves `rcx, rdx, r8, r9` in addition to all
//!   callee-saved registers (`rbx, rbp, rsp, r12..r15`), clobbering only `rax, rdi, rsi`,
//!   scratch `r10, r11`, XMM registers, and flags (`Free` also preserves `rax, rdi, rsi`).
use crate::x64::enc::*;
use crate::x64::runtime::XAsm;
use pon_ir::*;

/// Calls of these three keep `rcx, rdx, r8, r9` and all callee-saved registers,
/// overwriting only `rax, rdi, rsi`, scratch `r10, r11`, XMMs and flags.
pub fn all_for(platform: Platform) -> [(Runtime, CompiledFn); 4] {
    let linux = platform.os() == Os::Linux;
    [
        (Runtime::Malloc, malloc()),
        (Runtime::Realloc, realloc()),
        (Runtime::Free, free()),
        (Runtime::Refill, refill(linux)),
    ]
}

const UNIT: u32 = 13;
const MOST: u32 = 2048;
const SIZES: u32 = MOST / 16;
const UNITS: u32 = 22;
const PIECE: u32 = 27;

// State layout in bytes from `Target::Heap` (words 1..=SIZES are the 128 freelists).
const BASE: i32 = 0;
const NEXT: i32 = (SIZES + 1) as i32 * 8;
const LEFT: i32 = (SIZES + 2) as i32 * 8;
const POOL: i32 = (SIZES + 3) as i32 * 8;
const SIZE_OF: i32 = (SIZES + 4) as i32 * 8;
const COUNT: i32 = ((SIZE_OF as u32 + (1 << UNITS)).next_multiple_of(4096)) as i32;
const _: () = assert!((COUNT as usize + (2 << UNITS)) <= HEAP_SIZE);

const FEW: i32 = 16;

// Scratch registers never allocated by `pon_emit::ra`.
const A: u8 = R10;
const STATE: u8 = R11;

fn state(a: &mut XAsm, reg: u8) {
    a.addr(reg, Target::Heap);
}

/// `rdi` = bytes. Returns address in `rax` (or 0 on OOM).
fn malloc() -> CompiledFn {
    let mut a = XAsm::default();
    let start = a.here();
    lea(a.buf(), true, A, Mem::base(RDI, -1));
    shift_imm(a.buf(), Shift::Shr, true, A, 4);
    alu_ri(a.buf(), Alu::Cmp, true, A, SIZES as i32);
    let large = a.skip_jcc(Cc::AE);
    state(&mut a, STATE);
    lea(a.buf(), true, STATE, Mem::index(STATE, A, 3, 8));
    mov_rm(a.buf(), true, RAX, Mem::base(STATE, 0));
    test_rr(a.buf(), true, RAX, RAX);
    let empty = a.skip_jcc(Cc::E);
    mov_rm(a.buf(), true, A, Mem::base(RAX, 0));
    mov_mr(a.buf(), true, Mem::base(STATE, 0), A);
    ret(a.buf());

    a.land(large);
    test_rr(a.buf(), true, RDI, RDI);
    let nothing = a.skip_jcc(Cc::E);
    a.land(empty);
    a.jmp(Target::Runtime(Runtime::Refill));

    // Zero bytes still yields a distinct 16-byte block address (`0 - 1` landed in `large`).
    a.land(nothing);
    mov_imm32(a.buf(), false, RDI, 1);
    a.back_jmp(start);
    a.0
}

/// Checks whether `rdi` belongs to one of our slab units.
/// On fall-through: `A` (`r10`) = size class (`1..=SIZES`), `STATE` (`r11`) = `&heap`.
/// Otherwise jumps to one of the two returned patch offsets.
fn unit(a: &mut XAsm) -> [usize; 2] {
    state(a, STATE);
    mov_rr(a.buf(), true, A, RDI);
    alu_rm(a.buf(), Alu::Sub, true, A, Mem::base(STATE, BASE));
    shift_imm(a.buf(), Shift::Shr, true, A, UNIT as u8);
    alu_ri(a.buf(), Alu::Cmp, true, A, 1 << UNITS);
    let other = a.skip_jcc(Cc::AE);
    movzx_rm8(a.buf(), A, Mem::index(STATE, A, 0, SIZE_OF));
    test_rr(a.buf(), false, A, A);
    let other2 = a.skip_jcc(Cc::E);
    [other, other2]
}

/// `rdi` = block or 0. Preserves all allocatable GPRs including `rax`, `rdi`, `rsi`.
fn free() -> CompiledFn {
    let mut a = XAsm::default();
    test_rr(a.buf(), true, RDI, RDI);
    let nothing = a.skip_jcc(Cc::E);
    let other = unit(&mut a);
    lea(a.buf(), true, STATE, Mem::index(STATE, A, 3, 0));
    mov_rm(a.buf(), true, A, Mem::base(STATE, 0));
    mov_mr(a.buf(), true, Mem::base(RDI, 0), A);
    mov_mr(a.buf(), true, Mem::base(STATE, 0), RDI);
    a.land(nothing);
    ret(a.buf());

    for at in other {
        a.land(at);
    }
    save(&mut a);
    a.import(Import::C(CFn::Free));
    restore(&mut a, true);
    a.0
}

/// `rdi` = block or 0, `rsi` = new bytes. Returns address in `rax` (or 0, leaving old block intact).
fn realloc() -> CompiledFn {
    let mut a = XAsm::default();
    test_rr(a.buf(), true, RDI, RDI);
    let old = a.skip_jcc(Cc::NE);
    mov_rr(a.buf(), true, RDI, RSI);
    a.jmp(Target::Runtime(Runtime::Malloc));

    a.land(old);
    let other = unit(&mut a);
    shift_imm(a.buf(), Shift::Shl, true, A, 4);
    alu_rr(a.buf(), Alu::Cmp, true, RSI, A);
    let more = a.skip_jcc(Cc::A);
    mov_rr(a.buf(), true, RAX, RDI);
    ret(a.buf());

    a.land(more);
    push(a.buf(), RBP);
    mov_rr(a.buf(), true, RBP, RSP);
    alu_ri(a.buf(), Alu::Sub, true, RSP, 32);
    mov_mr(a.buf(), true, Mem::base(RBP, -8), RDI);
    mov_mr(a.buf(), true, Mem::base(RBP, -16), A);
    mov_rr(a.buf(), true, RDI, RSI);
    a.call(Target::Runtime(Runtime::Malloc));
    test_rr(a.buf(), true, RAX, RAX);
    let failed = a.skip_jcc(Cc::E);
    mov_rm(a.buf(), true, RDI, Mem::base(RBP, -8));
    mov_rm(a.buf(), true, A, Mem::base(RBP, -16));
    let again = a.here();
    alu_ri(a.buf(), Alu::Sub, true, A, 16);
    movdqu_rm(a.buf(), XMM0, Mem::index(RDI, A, 0, 0));
    movdqu_mr(a.buf(), Mem::index(RAX, A, 0, 0), XMM0);
    a.back_jcc(Cc::NE, again);
    mov_mr(a.buf(), true, Mem::base(RBP, -24), RAX);
    a.call(Target::Runtime(Runtime::Free));
    mov_rm(a.buf(), true, RAX, Mem::base(RBP, -24));
    a.land(failed);
    alu_ri(a.buf(), Alu::Add, true, RSP, 32);
    pop(a.buf(), RBP);
    ret(a.buf());

    for at in other {
        a.land(at);
    }
    save(&mut a);
    a.import(Import::C(CFn::Realloc));
    restore(&mut a, false);
    a.0
}

const FRAME: i32 = 96;
const SAVED_ALWAYS: [u8; 9] = [RCX, RDX, R8, R9, RBX, R12, R13, R14, R15];

/// Saves all registers required by the light-call ABI plus callee-saved registers,
/// keeping `rsp % 16 == 0` for outgoing C calls without altering `rdi`/`rsi`/`rax`.
fn save(a: &mut XAsm) {
    push(a.buf(), RBP);
    mov_rr(a.buf(), true, RBP, RSP);
    alu_ri(a.buf(), Alu::Sub, true, RSP, FRAME);
    for (i, &r) in SAVED_ALWAYS.iter().enumerate() {
        mov_mr(a.buf(), true, Mem::base(RBP, -((i as i32 + 1) * 8)), r);
    }
    mov_mr(a.buf(), true, Mem::base(RBP, -80), RAX);
    mov_mr(a.buf(), true, Mem::base(RBP, -88), RDI);
    mov_mr(a.buf(), true, Mem::base(RBP, -96), RSI);
}

fn restore(a: &mut XAsm, keep_rax: bool) {
    if keep_rax {
        mov_rm(a.buf(), true, RAX, Mem::base(RBP, -80));
        mov_rm(a.buf(), true, RDI, Mem::base(RBP, -88));
        mov_rm(a.buf(), true, RSI, Mem::base(RBP, -96));
    }
    for (i, &r) in SAVED_ALWAYS.iter().enumerate() {
        mov_rm(a.buf(), true, r, Mem::base(RBP, -((i as i32 + 1) * 8)));
    }
    alu_ri(a.buf(), Alu::Add, true, RSP, FRAME);
    pop(a.buf(), RBP);
    ret(a.buf());
}

/// Slow path for `Malloc` (`rdi` = bytes != 0): initializes the heap, refills an empty
/// size class from a pooled or fresh 8 KiB unit, reclaims fully-free units, or falls back to libc.
fn refill(linux: bool) -> CompiledFn {
    // Callee-saved registers live across `getenv` / `mmap` / `malloc`.
    const STATE_R: u8 = R12;
    const SIZE: u8 = R13;
    const COUNTS: u8 = R14;
    const START: u8 = R15;
    const AT: u8 = RBX;

    let mut a = XAsm::default();
    save(&mut a);
    state(&mut a, STATE_R);
    mov_rr(a.buf(), true, SIZE, RDI);
    mov_rm(a.buf(), true, START, Mem::base(STATE_R, BASE));
    test_rr(a.buf(), true, START, START);
    let ready = a.skip_jcc(Cc::NE);

    // One-time initialization.
    a.text(RDI, "PON_SYSTEM_MALLOC");
    a.import(Import::C(CFn::Getenv));
    mov_imm64(a.buf(), START, 1u64 << 63);
    test_rr(a.buf(), true, RAX, RAX);
    let watched = a.skip_jcc(Cc::NE);
    // Hint 2 TiB, far from PIE/brk/stack on Linux x86-64 so subsequent 128 MiB pieces stay contiguous.
    mov_imm64(a.buf(), RDI, 0x0200_0000_0000u64);
    map(&mut a, linux);
    mov_imm64(a.buf(), START, 1u64 << 63);
    alu_ri(a.buf(), Alu::Cmp, true, RAX, -1);
    let refused = a.skip_jcc(Cc::E);
    mov_rr(a.buf(), true, START, RAX);
    mov_mr(a.buf(), true, Mem::base(STATE_R, NEXT), START);
    mov_mi(a.buf(), true, Mem::base(STATE_R, LEFT), FEW);
    a.land(watched);
    a.land(refused);
    mov_mr(a.buf(), true, Mem::base(STATE_R, BASE), START);

    a.land(ready);
    alu_ri(a.buf(), Alu::Cmp, true, SIZE, MOST as i32);
    let large = a.skip_jcc(Cc::A);
    test_rr(a.buf(), true, START, START);
    let elsewhere = a.skip_jcc(Cc::S);

    // Obtain a unit (`AT`) from `POOL`, or carve the next one from the window.
    let again = a.here();
    mov_rm(a.buf(), true, AT, Mem::base(STATE_R, POOL));
    mov_rm(a.buf(), true, R10, Mem::base(STATE_R, LEFT));
    alu_ri(a.buf(), Alu::Sub, true, R10, 1);
    mov_mr(a.buf(), true, Mem::base(STATE_R, LEFT), R10);
    test_rr(a.buf(), true, AT, AT);
    let none = a.skip_jcc(Cc::E);
    mov_rm(a.buf(), true, R11, Mem::base(AT, 8));
    mov_mr(a.buf(), true, Mem::base(STATE_R, POOL), R11);
    let given_back = a.skip_jmp();

    a.land(none);
    mov_rm(a.buf(), true, AT, Mem::base(STATE_R, NEXT));
    test_rr(a.buf(), true, R10, R10);
    let search = a.skip_jcc(Cc::S);
    test_ri(a.buf(), false, AT, 1);
    let none_left = a.skip_jcc(Cc::NE);
    mov_rr(a.buf(), true, R11, AT);
    alu_rr(a.buf(), Alu::Sub, true, R11, START);
    test_ri(a.buf(), false, R11, (1 << PIECE) - 1);
    let inside = a.skip_jcc(Cc::NE);
    test_rr(a.buf(), true, R11, R11);
    let first = a.skip_jcc(Cc::E);
    mov_rr(a.buf(), true, R10, R11);
    shift_imm(a.buf(), Shift::Shr, true, R10, (UNIT + UNITS) as u8);
    test_rr(a.buf(), true, R10, R10);
    let beyond = a.skip_jcc(Cc::NE);
    mov_rr(a.buf(), true, RDI, AT);
    map(&mut a, linux);
    alu_rr(a.buf(), Alu::Cmp, true, RAX, AT);
    let mapped = a.skip_jcc(Cc::E);

    // Next piece could not be mapped contiguously; mark the window closed.
    a.land(beyond);
    lea(a.buf(), true, R10, Mem::base(AT, 1));
    mov_mr(a.buf(), true, Mem::base(STATE_R, NEXT), R10);
    let closed = a.skip_jmp();

    for at in [inside, first, mapped] {
        a.land(at);
    }
    lea(a.buf(), true, R10, Mem::base(AT, 1 << UNIT));
    mov_mr(a.buf(), true, Mem::base(STATE_R, NEXT), R10);

    // Cut `AT` into blocks of `((SIZE + 15) >> 4) * 16` bytes: first block is returned,
    // remaining blocks form the freelist for this size class.
    a.land(given_back);
    alu_ri(a.buf(), Alu::Add, true, SIZE, 15);
    shift_imm(a.buf(), Shift::Shr, true, SIZE, 4);
    mov_rr(a.buf(), true, R10, AT);
    alu_rr(a.buf(), Alu::Sub, true, R10, START);
    shift_imm(a.buf(), Shift::Shr, true, R10, UNIT as u8);
    mov_mr8(a.buf(), Mem::index(STATE_R, R10, 0, SIZE_OF), SIZE);
    // r11 = block bytes, r8 = last block start, r9 = second block (freelist head)
    mov_rr(a.buf(), true, R11, SIZE);
    shift_imm(a.buf(), Shift::Shl, true, R11, 4);
    lea(a.buf(), true, R8, Mem::base(AT, 1 << UNIT));
    alu_rr(a.buf(), Alu::Sub, true, R8, R11);
    lea(a.buf(), true, R9, Mem::index(AT, R11, 0, 0));
    mov_mr(a.buf(), true, Mem::index(STATE_R, SIZE, 3, 0), R9);
    let cut = a.here();
    lea(a.buf(), true, R10, Mem::index(R9, R11, 0, 0));
    alu_rr(a.buf(), Alu::Cmp, true, R10, R8);
    let last = a.skip_jcc(Cc::A);
    mov_mr(a.buf(), true, Mem::base(R9, 0), R10);
    mov_rr(a.buf(), true, R9, R10);
    a.back_jmp(cut);
    a.land(last);
    mov_mi(a.buf(), true, Mem::base(R9, 0), 0);
    mov_rr(a.buf(), true, RAX, AT);
    let done = a.here();
    restore(&mut a, false);

    // Fallback to libc `malloc`.
    for at in [large, elsewhere, none_left, closed] {
        a.land(at);
    }
    mov_rr(a.buf(), true, RDI, SIZE);
    a.import(Import::C(CFn::Malloc));
    a.back_jmp(done);

    // Reclaim units whose blocks are all free.
    // Pass 1: count free blocks per unit across all 128 freelists.
    a.land(search);
    lea(a.buf(), true, COUNTS, Mem::base(STATE_R, COUNT));
    mov_imm32(a.buf(), false, R10, 1);
    let size_loop = a.here();
    mov_rm(a.buf(), true, R11, Mem::index(STATE_R, R10, 3, 0));
    let block_loop = a.here();
    test_rr(a.buf(), true, R11, R11);
    let end = a.skip_jcc(Cc::E);
    mov_rr(a.buf(), true, R8, R11);
    alu_rr(a.buf(), Alu::Sub, true, R8, START);
    shift_imm(a.buf(), Shift::Shr, true, R8, UNIT as u8);
    movzx_rm16(a.buf(), R9, Mem::index(COUNTS, R8, 1, 0));
    alu_ri(a.buf(), Alu::Add, false, R9, 1);
    mov_mr16(a.buf(), Mem::index(COUNTS, R8, 1, 0), R9);
    mov_rm(a.buf(), true, R11, Mem::base(R11, 0));
    a.back_jmp(block_loop);
    a.land(end);
    alu_ri(a.buf(), Alu::Add, true, R10, 1);
    alu_ri(a.buf(), Alu::Cmp, true, R10, (SIZES + 1) as i32);
    a.back_jcc(Cc::NE, size_loop);

    // Pass 2: unlink blocks belonging to fully-free units and push those units to `POOL`.
    // rdi = address of prev link word, rcx = total bytes reclaimed.
    mov_imm32(a.buf(), false, R10, 1);
    alu_rr(a.buf(), Alu::Xor, false, RCX, RCX);
    let size_loop2 = a.here();
    lea(a.buf(), true, RDI, Mem::index(STATE_R, R10, 3, 0));
    mov_rm(a.buf(), true, R11, Mem::base(RDI, 0));
    mov_rr(a.buf(), true, RSI, R10);
    shift_imm(a.buf(), Shift::Shl, true, RSI, 4);
    alu_ri(a.buf(), Alu::Add, true, R10, 1);
    let block_loop2 = a.here();
    test_rr(a.buf(), true, R11, R11);
    let end2 = a.skip_jcc(Cc::E);
    mov_rm(a.buf(), true, RDX, Mem::base(R11, 0));
    mov_rr(a.buf(), true, R8, R11);
    alu_rr(a.buf(), Alu::Sub, true, R8, START);
    shift_imm(a.buf(), Shift::Shr, true, R8, UNIT as u8);
    movzx_rm16(a.buf(), R9, Mem::index(COUNTS, R8, 1, 0));
    alu_ri(a.buf(), Alu::Add, true, R9, 1);
    imul_rr(a.buf(), true, R9, RSI);
    alu_ri(a.buf(), Alu::Cmp, true, R9, 1 << UNIT);
    let free_unit = a.skip_jcc(Cc::A);
    mov_mr(a.buf(), true, Mem::base(RDI, 0), R11);
    mov_rr(a.buf(), true, RDI, R11);
    let stays = a.skip_jmp();
    a.land(free_unit);
    // Check `(block - START) & (UNIT_SIZE - 1) == 0` so 4 KiB-aligned `mmap` windows work too.
    mov_rr(a.buf(), true, R8, R11);
    alu_rr(a.buf(), Alu::Sub, true, R8, START);
    test_ri(a.buf(), false, R8, (1 << UNIT) - 1);
    let not_first = a.skip_jcc(Cc::NE);
    mov_rm(a.buf(), true, R8, Mem::base(STATE_R, POOL));
    mov_mr(a.buf(), true, Mem::base(R11, 8), R8);
    mov_mr(a.buf(), true, Mem::base(STATE_R, POOL), R11);
    alu_ri(a.buf(), Alu::Add, true, RCX, 1 << UNIT);
    a.land(stays);
    a.land(not_first);
    mov_rr(a.buf(), true, R11, RDX);
    a.back_jmp(block_loop2);
    a.land(end2);
    mov_mi(a.buf(), true, Mem::base(RDI, 0), 0);
    alu_ri(a.buf(), Alu::Cmp, true, R10, (SIZES + 1) as i32);
    a.back_jcc(Cc::NE, size_loop2);

    // Pass 3: zero `COUNTS` for all units up to `AT`, and set next reclaim threshold `LEFT`.
    mov_rr(a.buf(), true, R10, AT);
    alu_rr(a.buf(), Alu::Sub, true, R10, START);
    mov_rr(a.buf(), true, R11, R10);
    shift_imm(a.buf(), Shift::Shr, true, R11, (UNIT - 1) as u8);
    alu_rr(a.buf(), Alu::Add, true, R11, COUNTS);
    alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
    let clear = a.here();
    mov_mr(a.buf(), true, Mem::base(COUNTS, 0), RAX);
    alu_ri(a.buf(), Alu::Add, true, COUNTS, 8);
    alu_rr(a.buf(), Alu::Cmp, true, COUNTS, R11);
    a.back_jcc(Cc::B, clear);
    alu_rr(a.buf(), Alu::Sub, true, R10, RCX);
    shift_imm(a.buf(), Shift::Shr, true, R10, (UNIT + 2) as u8);
    alu_ri(a.buf(), Alu::Add, true, R10, FEW);
    mov_mr(a.buf(), true, Mem::base(STATE_R, LEFT), R10);
    a.back_jmp(again);
    a.0
}

/// Maps a 128 MiB piece at `rdi` (`PROT_READ | PROT_WRITE`, `MAP_PRIVATE | MAP_ANON | MAP_NORESERVE`).
fn map(a: &mut XAsm, linux: bool) {
    let flags = if linux { 0x4022 } else { 0x1042 };
    mov_imm32(a.buf(), false, RSI, 1 << PIECE);
    mov_imm32(a.buf(), false, RDX, 3);
    mov_imm32(a.buf(), false, RCX, flags);
    mov_imm32(a.buf(), true, R8, -1);
    alu_rr(a.buf(), Alu::Xor, false, R9, R9);
    a.import(Import::C(CFn::Mmap));
}
