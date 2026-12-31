//! The allocator of release builds: `Runtime::Malloc`, `Realloc`, `Free` and `Refill`.
//!
//! Blocks of up to 2048 bytes come in 128 sizes, 16 bytes apart. A freed block is put on the
//! list of its size, where the next one of that size is taken from. The rest is `Refill`: an empty list gets a
//! *unit* of 8 KB, cut into blocks of one size. Units lie one after the other in a window of
//! addresses, so what a block's address has in front of its last 13 bits tells the unit, and a byte for
//! each unit tells the size, or that the unit is not ours: the system may put its blocks between the units. Everything larger is the system's, whose `realloc` can move pages.
//!
//! Units whose blocks are all free are found and used for other sizes when, since the last time, so many
//! were needed as a quarter of those in use then, and 16 more.
//!
//! The state is at `Target::Heap`, all zero when the program starts. If the environment has a variable
//! `TOVI_SYSTEM_MALLOC`, the lists stay empty and every call goes on to the system, so
//! tools that watch memory see everything (`tovi_fuzz`).
//!
//! The calls follow the C ABI, but overwrite less, see `all`.
use crate::enc::*;
use crate::runtime::Asm;
use tovi_ir::*;

/// Calls of these three keep all of x0-x28 but their result and arguments, and lose all of
/// v0-v7 and v16-v31, x16, x17 and the flags. `Refill` too, which is only for them.
pub fn all_for(platform: Platform) -> [(Runtime, CompiledFn); 4] {
    let linux = platform.os() != Os::MacOs;
    [(Runtime::Malloc, malloc()), (Runtime::Realloc, realloc()), (Runtime::Free, free()), (Runtime::Refill, refill(linux))]
}

const UNIT: u32 = 13;
/// Of the largest block.
const MOST: u32 = 2048;
const SIZES: u32 = MOST / 16;
/// The window has 2^22 units, 32 GB, and is mapped in pieces of 128 MB: a larger mapping takes the
/// kernel time for each such piece.
const UNITS: u32 = 22;
const PIECE: u32 = 27;

// The state, as offsets in 8 bytes. Words 1 to `SIZES` are the first free block of 16, 32, .. bytes.
/// Where the window begins. 0 at the start, and 2^63 if the system does everything: that is far beyond
/// the window for every address.
const BASE: u32 = 0;
/// The first unit that was never used, plus 1 when no more can be had.
const NEXT: u32 = SIZES + 1;
/// How many more units may be needed before free ones are looked for.
const LEFT: u32 = SIZES + 2;
/// Units without a size. The second word of each leads to the next one.
const POOL: u32 = SIZES + 3;
/// A byte for each unit: how many times 16 bytes its blocks have, or 0 if we never used it.
const SIZE_OF: u32 = (SIZES + 4) * 8;
/// 16 bits for each unit, all 0 but during a search. From the next 4 KB on.
const COUNT: u32 = (SIZE_OF + (1 << UNITS)).next_multiple_of(4096);
const _: () = assert!((COUNT + (2 << UNITS)) as usize <= HEAP_SIZE && COUNT >> 12 < 4096);

/// The least that `LEFT` is set to.
const FEW: u32 = 16;

/// Not used by the register allocators, and changed by calls anyway.
const A: u32 = 16;
const STATE: u32 = 17;

/// It begins with a page, so half of an address is enough.
fn state(a: &mut Asm, reg: u32) {
    a.0.relocs.push(Reloc { at: a.here(), kind: RelocKind::Page21, target: Target::Heap });
    a.put(&[adrp(reg)]);
}
fn go(a: &mut Asm, r: Runtime) { a.branch(Target::Runtime(r)) }

/// x0 = bytes. Gives the address or 0.
fn malloc() -> CompiledFn {
    let mut a = Asm::default();
    let start = a.here();
    a.put(&[sub_imm(true, A, 0, 1), shift_imm(LSR, true, A, A, 4), cmp(A, SIZES)]);
    let large = a.skip(b_cond(HS));
    state(&mut a, STATE);
    a.put(&[shifted(ADD, true, STATE, STATE, A, LSL, 3), ldr_x(0, STATE, 1)]);
    let empty = a.skip(cbz(true, 0));
    a.put(&[ldr_x(A, 0, 0), str_x(A, STATE, 1), RET]);
    a.land(empty);
    a.put(&[add_imm(true, 0, A, 1), shift_imm(LSL, true, 0, 0, 4)]);
    a.land(large);
    let nothing = a.skip(cbz(true, 0));
    go(&mut a, Runtime::Refill);
    // Nothing is one byte, so that it has an address too. It comes here because 0 - 1 is large.
    a.land(nothing);
    a.put(&[movz(true, 0, 1, 0)]);
    a.back(B, start);
    a.0
}

/// A = how many times 16 bytes the block x0 has, if it is ours; STATE = the state. Otherwise it branches.
fn unit(a: &mut Asm) -> [u32; 2] {
    state(a, STATE);
    a.put(&[
        ldr_x(A, STATE, BASE),
        shifted(SUB, true, A, 0, A, LSL, 0),
        shift_imm(LSR, true, A, A, UNIT),
        cmp(A, 1 << (UNITS - 12) | 1 << 12),
    ]);
    let other = a.skip(b_cond(HS));
    a.put(&[add_reg(true, A, STATE, A), mem_imm(Mem::int(0, false, true), A, A, SIZE_OF as i64).unwrap()]);
    let other2 = a.skip(cbz(false, A));
    [other, other2]
}

/// x0 = a block, or 0. It is still in x0 afterwards.
fn free() -> CompiledFn {
    let mut a = Asm::default();
    let nothing = a.skip(cbz(true, 0));
    let other = unit(&mut a);
    a.put(&[shifted(ADD, true, STATE, STATE, A, LSL, 3), ldr_x(A, STATE, 0), str_x(A, 0, 0), str_x(0, STATE, 0)]);
    a.land(nothing);
    a.put(&[RET]);
    for at in other { a.land(at) }
    save(&mut a);
    a.import(Import::C(CFn::Free));
    a.put(&[ldr_x(0, SP, 2)]);
    restore(&mut a);
    a.0
}

/// x0 = a block or 0, x1 = bytes. Gives the address, or 0, and then the block is as it was.
fn realloc() -> CompiledFn {
    let mut a = Asm::default();
    let old = a.skip(cbnz(true, 0));
    a.put(&[mov(0, 1)]);
    go(&mut a, Runtime::Malloc);
    a.land(old);
    let other = unit(&mut a);
    a.put(&[shift_imm(LSL, true, A, A, 4), shifted(SUBS, true, ZR, 1, A, LSL, 0)]);
    let more = a.skip(b_cond(HI));
    a.put(&[RET]);
    a.land(more);
    a.put(&[stp_pre(FP, LR, SP, -32), add_imm(true, FP, SP, 0), stp(0, A, SP, 16), mov(0, 1)]);
    a.call(Target::Runtime(Runtime::Malloc));
    let failed = a.skip(cbz(true, 0));
    a.put(&[ldp(1, A, SP, 16)]);
    let again = a.here();
    let q = |load| Mem::float(4, load);
    a.put(&[subs_imm(true, A, A, 16), mem_reg(q(true), 0, 1, A, false), mem_reg(q(false), 0, 0, A, false)]);
    a.back(b_cond(NE), again);
    a.put(&[str_x(0, SP, 2), mov(0, 1)]);
    a.call(Target::Runtime(Runtime::Free));
    a.put(&[ldr_x(0, SP, 2)]);
    a.land(failed);
    a.put(&[ldp_post(FP, LR, SP, 32), RET]);
    for at in other { a.land(at) }
    save(&mut a);
    a.import(Import::C(CFn::Realloc));
    restore(&mut a);
    a.0
}

const FRAME: i32 = 176;
/// Keeps x1-x15 and x19-x21, and x0 at sp + 16.
fn save(a: &mut Asm) {
    a.put(&[stp_pre(FP, LR, SP, -FRAME), add_imm(true, FP, SP, 0)]);
    for r in 0..8 { a.put(&[stp(r * 2, r * 2 + 1, SP, 16 + r as i32 * 16)]) }
    a.put(&[stp(19, 20, SP, 144), str_x(21, SP, 20)]);
}
/// All of them but x0, and returns.
fn restore(a: &mut Asm) {
    a.put(&[ldp(19, 20, SP, 144), ldr_x(21, SP, 20), ldr_x(1, SP, 3)]);
    for r in 1..8 { a.put(&[ldp(r * 2, r * 2 + 1, SP, 16 + r as i32 * 16)]) }
    a.put(&[ldp_post(FP, LR, SP, FRAME), RET]);
}

/// Malloc for all that has no block waiting: x0 = bytes, not 0. It also starts the heap.
fn refill(linux: bool) -> CompiledFn {
    // Those of the caller stay as they are, so calls in between do not matter to them.
    const STATE: u32 = 20;
    const COUNTS: u32 = 21;
    /// Bytes, and later how many times 16.
    const SIZE: u32 = 19;
    // These are lost in calls.
    const START: u32 = 8;
    const AT: u32 = 9;
    let mut a = Asm::default();
    save(&mut a);
    state(&mut a, STATE);
    a.put(&[mov(SIZE, 0), ldr_x(START, STATE, BASE)]);
    let ready = a.skip(cbnz(true, START));
    a.text(0, "TOVI_SYSTEM_MALLOC");
    a.import(Import::C(CFn::Getenv));
    a.put(&[movz(true, START, 0x8000, 3)]);
    let watched = a.skip(cbnz(true, 0));
    // Far from where the system usually puts things, so that the next pieces are free too.
    a.put(&[movz(true, 0, 0x200, 2)]);
    map(&mut a, linux);
    a.put(&[movz(true, START, 0x8000, 3), adds_imm(true, ZR, 0, 1)]);
    let refused = a.skip(b_cond(EQ));
    a.put(&[mov(START, 0), str_x(START, STATE, NEXT), movz(true, AT, FEW, 0), str_x(AT, STATE, LEFT)]);
    a.land(watched);
    a.land(refused);
    a.put(&[str_x(START, STATE, BASE)]);
    a.land(ready);
    a.put(&[cmp(SIZE, MOST)]);
    let large = a.skip(b_cond(HI));
    a.put(&[cmp(START, 0)]);
    let elsewhere = a.skip(b_cond(LT));

    // AT = a unit that was given back, or else the next one.
    let again = a.here();
    a.put(&[ldr_x(AT, STATE, POOL), ldr_x(15, STATE, LEFT), sub_imm(true, 15, 15, 1), str_x(15, STATE, LEFT)]);
    let none = a.skip(cbz(true, AT));
    a.put(&[ldr_x(10, AT, 1), str_x(10, STATE, POOL)]);
    let given_back = a.skip(B);
    a.land(none);
    a.put(&[ldr_x(AT, STATE, NEXT), cmp(15, 0)]);
    let search = a.skip(b_cond(LT));
    a.put(&[logic_imm(AND, true, 12, AT, bitmask(1, true).unwrap())]);
    let none_left = a.skip(cbnz(true, 12));
    a.put(&[shifted(SUB, true, 11, AT, START, LSL, 0), logic_imm(AND, true, 12, 11, bitmask((1 << PIECE) - 1, true).unwrap())]);
    let inside = a.skip(cbnz(true, 12));
    let first = a.skip(cbz(true, 11));
    a.put(&[shift_imm(LSR, true, 12, 11, UNIT + UNITS)]);
    let beyond = a.skip(cbnz(true, 12));
    a.put(&[mov(0, AT)]);
    map(&mut a, linux);
    a.put(&[ldr_x(AT, STATE, NEXT), ldr_x(START, STATE, BASE), shifted(SUBS, true, ZR, 0, AT, LSL, 0)]);
    let mapped = a.skip(b_cond(EQ));
    // Somebody else is there. What is left over at another address costs nothing.
    a.land(beyond);
    a.put(&[add_imm(true, AT, AT, 1), str_x(AT, STATE, NEXT)]);
    let closed = a.skip(B);
    for at in [inside, first, mapped] { a.land(at) }
    a.put(&[add_imm(true, 10, AT, 2 | 1 << 12), str_x(10, STATE, NEXT)]);

    // Cut it: the first block is the result, the others become the list.
    a.land(given_back);
    a.put(&[
        add_imm(true, SIZE, SIZE, 15),
        shift_imm(LSR, true, SIZE, SIZE, 4),
        shifted(SUB, true, 10, AT, START, LSL, 0),
        shifted(ADD, true, 10, STATE, 10, LSR, UNIT),
        mem_imm(Mem::int(0, false, false), SIZE, 10, SIZE_OF as i64).unwrap(),
        // x11 = bytes of a block, x12 = where the last one may begin
        shift_imm(LSL, true, 11, SIZE, 4),
        add_imm(true, 12, AT, 2 | 1 << 12),
        shifted(SUB, true, 12, 12, 11, LSL, 0),
        add_reg(true, 13, AT, 11),
        shifted(ADD, true, 14, STATE, SIZE, LSL, 3),
        str_x(13, 14, 0),
    ]);
    let cut = a.here();
    a.put(&[add_reg(true, 14, 13, 11), shifted(SUBS, true, ZR, 14, 12, LSL, 0)]);
    let last = a.skip(b_cond(HI));
    a.put(&[str_x(14, 13, 0), mov(13, 14)]);
    a.back(B, cut);
    a.land(last);
    a.put(&[str_x(ZR, 13, 0), mov(0, AT)]);
    let done = a.here();
    restore(&mut a);

    for at in [large, elsewhere, none_left, closed] { a.land(at) }
    a.put(&[mov(0, SIZE)]);
    a.import(Import::C(CFn::Malloc));
    a.back(B, done);

    // Look for units whose blocks are all free. First count the free ones in each unit.
    a.land(search);
    a.put(&[add_imm(true, COUNTS, STATE, COUNT >> 12 | 1 << 12), movz(true, 10, 1, 0)]);
    let size = a.here();
    a.put(&[ldr_xl(11, STATE, 10)]);
    let block = a.here();
    let end = a.skip(cbz(true, 11));
    a.put(&[
        shifted(SUB, true, 12, 11, START, LSL, 0),
        shift_imm(LSR, true, 12, 12, UNIT),
        mem_reg(Mem::int(1, false, true), 13, COUNTS, 12, true),
        add_imm(true, 13, 13, 1),
        mem_reg(Mem::int(1, false, false), 13, COUNTS, 12, true),
        ldr_x(11, 11, 0),
    ]);
    a.back(B, block);
    a.land(end);
    a.put(&[add_imm(true, 10, 10, 1), cmp(10, SIZES + 1)]);
    a.back(b_cond(NE), size);
    // Then take the blocks of those units off the lists. x1 = where the address of the next block
    // that stays goes, x2 = how many bytes the units have.
    a.put(&[movz(true, 10, 1, 0), movz(true, 2, 0, 0)]);
    let size = a.here();
    a.put(&[shifted(ADD, true, 1, STATE, 10, LSL, 3), ldr_x(11, 1, 0), shift_imm(LSL, true, 15, 10, 4), add_imm(true, 10, 10, 1)]);
    let block = a.here();
    let end = a.skip(cbz(true, 11));
    a.put(&[
        ldr_x(3, 11, 0),
        shifted(SUB, true, 12, 11, START, LSL, 0),
        shift_imm(LSR, true, 12, 12, UNIT),
        mem_reg(Mem::int(1, false, true), 13, COUNTS, 12, true),
        // Is there no room for one more?
        madd(true, 13, 13, 15, 15),
        cmp(13, 2 | 1 << 12),
    ]);
    let free = a.skip(b_cond(HI));
    a.put(&[str_x(11, 1, 0), mov(1, 11)]);
    let stays = a.skip(B);
    a.land(free);
    a.put(&[logic_imm(AND, true, 12, 11, bitmask((1 << UNIT) - 1, true).unwrap())]);
    let not_first = a.skip(cbnz(true, 12));
    a.put(&[ldr_x(12, STATE, POOL), str_x(12, 11, 1), str_x(11, STATE, POOL), add_imm(true, 2, 2, 2 | 1 << 12)]);
    a.land(stays);
    a.land(not_first);
    a.put(&[mov(11, 3)]);
    a.back(B, block);
    a.land(end);
    a.put(&[str_x(ZR, 1, 0), cmp(10, SIZES + 1)]);
    a.back(b_cond(NE), size);
    // No counts for the next time, and when that is.
    a.put(&[shifted(SUB, true, 10, AT, START, LSL, 0), shifted(ADD, true, 11, COUNTS, 10, LSR, UNIT - 1)]);
    let clear = a.here();
    a.put(&[mem_post(Mem::int(3, false, false), ZR, COUNTS, 8), shifted(SUBS, true, ZR, COUNTS, 11, LSL, 0)]);
    a.back(b_cond(LO), clear);
    a.put(&[
        shifted(SUB, true, 10, 10, 2, LSL, 0),
        shift_imm(LSR, true, 10, 10, UNIT + 2),
        add_imm(true, 10, 10, FEW),
        str_x(10, STATE, LEFT),
    ]);
    a.back(B, again);
    a.0
}

fn cmp(n: u32, imm: u32) -> u32 { subs_imm(true, ZR, n, imm) }
/// ldr t, [n, m, lsl 3]
fn ldr_xl(t: u32, n: u32, m: u32) -> u32 { mem_reg(Mem::int(3, false, true), t, n, m, true) }

/// Maps a piece at x0 if nothing is there, and elsewhere otherwise. Gives the address or -1.
fn map(a: &mut Asm, linux: bool) {
    // Read and write; private, not of a file, and nothing set aside for it.
    let flags = if linux { 0x4022 } else { 0x1042 };
    a.put(&[movz(true, 1, 1 << (PIECE - 16), 1), movz(false, 2, 3, 0), movz(false, 3, flags, 0), movn(false, 4, 0, 0), movz(true, 5, 0, 0)]);
    a.import(Import::C(CFn::Mmap));
}
