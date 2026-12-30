//! The code generator proper. Steps, each linear in the size of the function:
//!
//! 1. `scan_blocks`: reachability, loop extents, which blocks need no code.
//! 2. `scan_insts`: use counts, live intervals and weights of locals.
//! 3. `allocate`: linear scan over the intervals.
//! 4. `emit_*`: code for hot blocks, then cold ones, then trap stubs.
//! 5. `finish`: prologue (now that the frame size is known) and branch fixups.
//!
//! Registers: x0-x15 hold locals that are never live across a call, and
//! block-local values. x19-x28 hold locals and values that are. x17 holds the
//! constant operand of an instruction. x16 is scratch, but only between an
//! instruction's `dst` and its end, because spilling may overwrite it.
//! F64: d0-d7 and d16-d29 are like x0-x15, d8-d15 hold locals that live across
//! calls, d31 is like x17 and d30 is scratch. All of this file numbers the
//! d registers from 32, so that one set of masks and tables covers everything.
//!
//! Integers below 32 bits are kept extended to 32 bits by their own sign, in
//! registers and in `Kind::Const`; see `canon`.
//!
//! Frame, from sp up: arguments of printf, locals, spill slots if there are
//! big `IrFn::slots`, those slots, more spill slots, saved registers.

use crate::enc::*;
use crate::table::{FEW_ARM64, Tables};
use crate::*;
use std::cell::Cell;

const NONE: u32 = u32::MAX;
const X16: u32 = 16;
const X17: u32 = 17;
/// d0.
const D0: u32 = 32;
const D30: u32 = 62;
const D31: u32 = 63;
/// The registers of one kind: x or d.
const X_FILE: u64 = 0xFFFF_FFFF;
const D_FILE: u64 = !X_FILE;
/// x0-x15, d0-d7 and d16-d29.
const CALLER_SAVED: u64 = 0xFFFF | 0x3FFF_00FF << 32;
/// Caller-saved registers that locals may take: x0-x7 and x13-x15, d0-d7 and
/// d16-d23. The others, five of x and six of d, are always left for values,
/// which is what the hungriest instruction needs.
const LOCAL_CALLER: u64 = 0xE0FF | 0x00FF_00FF << 32;
/// Registers for arguments. Others are better for anything else.
const ARGUMENTS: u64 = 0xFF | 0xFF << 32;
const FIRST_CALLEE: u32 = 19;
const CALLEE_COUNT: u32 = 10;
/// x19-x28 and d8-d15.
const ALL_CALLEE: u64 = ((1 << CALLEE_COUNT) - 1) << FIRST_CALLEE | 0xFF00 << 32;
/// Uses a local needs before saving and restoring one more register pays off.
const NEW_CALLEE_WEIGHT: u32 = 3;
/// Longest loop header copied to the bottom of its loop.
const MAX_HEADER_COPY: u32 = 12;
/// Longest block that may run before the frame is set up. With one value per
/// instruction, x8-x15 always suffice.
const MAX_EARLY_BLOCK: u32 = 8;
const PAGE: u32 = 16384;
/// Frames below this size are not touched.
const SMALL_FRAME: u32 = 4096;
/// Largest `Inst::Copy` done without calling memcpy.
const MAX_INLINE_COPY: u32 = 128;
/// Slots of more bytes than this in all get spill slots below them, where
/// one instruction reaches those.
const BIG_SLOTS: u64 = 4096;
/// Spill slots put there.
const LOW_SPILLS: u32 = 8;
/// Words in which it is noted, for each block, which locals are set. A function
/// that needs more gets all of its locals cleared.
const MAX_SET_WORDS: usize = 1 << 20;
/// Frames are cut off here. No stack is that big, so the prologue of such a
/// function always faults.
const MAX_FRAME: u64 = 1 << 30;

thread_local! {
    /// Buffers are reused, so compiling a function allocates only its result.
    static GEN: Cell<Option<Box<Gen>>> = const { Cell::new(None) };
}

pub fn compile(f: &IrFn, platform: Platform) -> CompiledFn {
    let mut g = GEN.take().unwrap_or_default();
    g.lse = platform.has_lse();
    g.far = false;
    g.linux = platform.os() == Os::Linux;
    let out = g.run(f).unwrap_or_else(|| {
        // Some conditional branch could not reach its target. Use the long
        // form of every branch instead.
        g.far = true;
        g.run(f).expect("function exceeds 128 MB of code")
    });
    GEN.set(Some(g));
    CompiledFn { tables: f.tables.clone(), ..out }
}

#[derive(Clone, Copy, Default)]
struct BlockInfo {
    /// Position of the first instruction, in `scan_insts`'s numbering.
    pos: u32,
    /// Position of the last jump back to this block, or 0. Extended so that
    /// loops which overlap are nested.
    loop_end: u32,
    /// Where a jump here really goes: elsewhere if the block is just a jump.
    fwd: u32,
    /// The block whose code follows this one's.
    next: u32,
    /// Offset of the code in `Gen::code`.
    label: u32,
    preds: u32,
    live: bool,
    cold: bool,
}

#[derive(Clone, Copy)]
struct LocalInfo {
    /// Live interval, in instruction positions. Parameters start at 0.
    lo: u32,
    hi: u32,
    weight: u32,
    /// Stack slot, if `reg` is NO_REG.
    slot: u32,
    /// The value known to equal this stack local, if it is still in use and
    /// its `home` is `slot`.
    cached: u32,
    reg: u8,
    /// Preferred register.
    hint: u8,
    read: bool,
}
const NO_REG: u8 = 0xFF;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// In `reg`, and `Gen::owner[reg]` is this value.
    Reg,
    /// The constant `data`.
    Const,
    /// In stack slot `home`.
    Mem,
    /// Condition code `reg` of the current flags; `Gen::flags` is this value.
    Flags,
    /// Same as value `data`, which counts the uses of both.
    Alias,
    // The rest are folded into the instruction that uses them.
    /// `data` packs source value, amount and shift kind.
    Shift,
    /// `data` packs the two factors.
    Mul,
    /// Whether value `data` is zero (or not, by F_NONZERO).
    IsZero,
    /// An address: `data` packs a base value and an index value or NONE. `reg`
    /// is what to shift the index by and `home` an offset to add, an i32.
    Addr,

    // These take no register until one is needed, like constants.
    /// The address sp + `data`.
    Slot,
    /// The address of `Gen::strs[data]`.
    Str,
    /// The address of `IrFn::tables[data]`.
    Table,
    /// The address of the function `data`.
    Func,
}

const F_CROSSES_CALL: u8 = 1;
/// Bits 32-63 of the register are known to be zero.
const F_CLEAN: u8 = 2;
const F_NONZERO: u8 = 4;
const F_64: u8 = 8;
/// The value is an F64. Set by `scan_insts`.
const F_FLOAT: u8 = 16;
/// The value is the address of a load, a store or a short copy, and can be
/// folded into it if that is its only use. Set by `scan_insts`.
const F_ADDRESS: u8 = 32;
/// What `Gen::define` keeps.
const F_SCANNED: u8 = F_CROSSES_CALL | F_FLOAT | F_ADDRESS;

#[derive(Clone, Copy)]
struct Val {
    data: u64,
    /// Uses in the whole block.
    uses: u32,
    /// Uses not yet emitted.
    rem: u32,
    /// Stack slot holding a copy, or NONE.
    home: u32,
    kind: Kind,
    reg: u8,
    /// Preferred register.
    hint: u8,
    flags: u8,
}

/// A branch at `at` to code that panics, which will be at `target`. `trap` is
/// a trap number or, from FIRST_BOUNDS on, says which of `Gen::bounds`.
#[derive(Clone, Copy)]
struct Stub { at: u32, target: u32, trap: u32, pos: Pos }
const FIRST_BOUNDS: u32 = 16;
#[derive(Clone, Copy)]
enum Operand { Reg(u32), Const(u64) }
/// A place in memory: base register (or SP) + index register << shift + offset.
#[derive(Clone, Copy)]
struct Place { base: u32, index: Option<(u32, u32)>, off: i64 }
struct Fix { at: u32, block: u32 }
struct Loop { start: u32, end: u32 }

#[derive(Default)]
struct Gen {
    lse: bool,
    unwinds: bool,
    far: bool,
    linux: bool,
    blocks: Vec<BlockInfo>,
    locals: Vec<LocalInfo>,
    vals: Vec<Val>,
    /// Locals in order of `lo`.
    order: Vec<u32>,
    /// Positions of calls.
    calls: Vec<u32>,
    loops: Vec<Loop>,
    /// Registers in which the parameters arrive.
    params: [u8; 16],
    /// Bits of locals: for each block those that are set on every way there,
    /// and those that are set at the current instruction.
    set_before: Vec<u64>,
    set_now: Vec<u64>,
    /// Bits of locals that may be read before they are set. They count as 0
    /// then, so they are cleared at the start.
    unset: Vec<u64>,
    any_unset: bool,
    /// Weight of integer values that are live across calls.
    crossing_weight: u32,
    /// Stack words for variadic arguments.
    out_words: u32,

    /// Registers block-local values may use.
    pool: u64,
    /// Callee-saved registers reserved for values that cross calls.
    spare: u64,
    callee_used: u64,
    /// Registers holding a value that still has uses, and which value.
    /// For a register assigned to a local this is a value that must be moved
    /// away before the local changes.
    occupied: u64,
    owner: Owners,
    /// Registers the current instruction reads.
    lock: u64,
    flags: u32,
    /// Slots from here on are spill slots.
    first_spill: u32,
    slot_count: u32,
    free_slots: Vec<u32>,
    /// Offsets of `IrFn::slots` from sp.
    slot_at: Vec<u32>,

    // About the block being emitted.
    end: u32,
    returned: u32,
    branched_on: u32,

    code: Vec<u32>,
    head: Vec<u32>,
    relocs: Vec<Reloc>,
    callers: Vec<Caller>,
    strs: Vec<Vec<u8>>,
    fixes: Vec<Fix>,
    stubs: Vec<Stub>,
    pads: Vec<(u32, u32)>,
    trap_pads: Vec<(usize, u32)>,
    /// Where the code of the last IR block begins, and its first stub: a repeated
    /// loop condition is not part of the block it is repeated in.
    begin: (u32, usize),
    resumes: Vec<u32>,
    /// Index and length of failed `Inst::Bounds`.
    bounds: Vec<(Operand, Operand)>,
    /// Arguments of a call that are not in registers yet; empty in between.
    loads: Vec<(u32, Kind, u64)>,
    /// Places where the function returns.
    rets: Vec<u32>,
    /// Branches to the code shared by all panics of the function.
    panics: Vec<u32>,
    /// Length of the code that runs before the prologue.
    early: u32,
    fmt: Vec<u8>,
    tables: Tables,
    /// The places in them have 32 bits, as code may be more than 128 KB away.
    wide: bool,
    /// Where a table has its address computed, and which one.
    table_at: Vec<(u32, usize)>,
    /// Something is too far away from a table.
    unfit: bool,
}

fn successors(t: &Term) -> ([u32; 2], usize) {
    match t {
        Term::Jump(b) => ([b.0, 0], 1),
        Term::Branch { then, els, .. } => ([then.0, els.0], 2),
        _ => ([0, 0], 0),
    }
}

/// The value held by each register, for `Gen::occupied`.
struct Owners([u32; 64]);
impl Default for Owners {
    fn default() -> Owners { Owners([0; 64]) }
}

fn is_print(i: &Inst) -> bool {
    matches!(i, Inst::PrintStr(_) | Inst::PrintVal { .. } | Inst::PrintFixed { .. } | Inst::PrintBytes { .. })
}

/// Whether the instruction is, or may be, implemented by a call.
fn is_call(i: &Inst) -> bool {
    match i {
        Inst::Call { .. } | Inst::CallAt { .. } | Inst::Atomic { .. } | Inst::CallC { .. } | Inst::Format { .. } | Inst::FormatFixed { .. } => true,
        Inst::Bin { op: BinOp::Rem, ty, .. } if ty.is_float() => true,
        Inst::Copy { size, .. } => *size > MAX_INLINE_COPY,
        i => is_print(i),
    }
}

impl Gen {
    fn run(&mut self, f: &IrFn) -> Option<CompiledFn> {
        // Of a function that large hardly anything is known to be near.
        self.tables = Tables::default();
        if !self.far { self.tables.find(f, FEW_ARM64) }
        // Few instructions of the IR are more than 4 of the machine.
        self.wide = f.insts.len() > 8000;
        let regular = self.scan_blocks(f);
        let words = f.locals.len().div_ceil(64);
        self.unset.clear();
        self.unset.resize(words, 0);
        self.any_unset = !regular || words * f.blocks.len() > MAX_SET_WORDS;
        if self.any_unset {
            self.unset.fill(!0);
        }
        self.scan_insts(f, regular);
        if self.any_unset && regular {
            // Most functions have none. Now their intervals begin at the start.
            self.scan_insts(f, regular);
        }
        self.unwinds = cleanup() && (!self.calls.is_empty() || f.blocks.iter().any(|b| matches!(b.term, Term::Panic { .. }))
            || f.insts.iter().any(|i| matches!(i, Inst::PanicBytes { .. } | Inst::Bounds { .. }
                | Inst::Bin { trap: true, .. } | Inst::Bin { op: BinOp::Div | BinOp::Rem, .. } | Inst::Neg { trap: true, .. })));
        self.allocate(f);
        self.emit(f);
        self.finish()
    }

    // ------------------------------------------------------------ Analysis

    /// Returns whether every reachable block can be reached from the entry
    /// through blocks of increasing number only. Any natural lowering of
    /// structured code has this property; `scan_insts` relies on it.
    fn scan_blocks(&mut self, f: &IrFn) -> bool {
        let n = f.blocks.len();
        self.blocks.clear();
        self.blocks.resize(n, BlockInfo::default());
        self.blocks[0].live = true;
        let mut regular = true;
        let mut pos = 1;
        for (b, blk) in f.blocks.iter().enumerate() {
            if !self.blocks[b].live {
                continue;
            }
            self.blocks[b].pos = pos;
            pos += blk.end - blk.start + 1;
            let (succ, n) = successors(&blk.term);
            for &t in &succ[..n] {
                let to = &mut self.blocks[t as usize];
                if t as usize <= b {
                    regular &= to.live;
                    to.loop_end = pos - 1;
                }
                to.live = true;
                to.preds += 1;
            }
        }
        if !regular {
            // Jumps back may have been missed above, so assume there are some.
            self.blocks[0].loop_end = pos;
            let mut work: Vec<u32> = vec![0];
            let mut seen = vec![false; n];
            seen[0] = true;
            while let Some(b) = work.pop() {
                self.blocks[b as usize].live = true;
                let (succ, n) = successors(&f.blocks[b as usize].term);
                for &t in &succ[..n] {
                    if !std::mem::replace(&mut seen[t as usize], true) {
                        work.push(t);
                    }
                }
            }
        }

        let only_jumps = |b: usize| f.blocks[b].start == f.blocks[b].end && matches!(f.blocks[b].term, Term::Jump(_));
        let mut next = NONE;
        self.loops.clear();
        for b in (0..n).rev() {
            let BlockInfo { pos, loop_end: mut end, .. } = self.blocks[b];
            if end != 0 {
                // `loops` holds disjoint loops further on, nearest last.
                while let Some(l) = self.loops.pop_if(|l| l.start <= end) {
                    end = end.max(l.end);
                }
                self.loops.push(Loop { start: pos, end });
                self.blocks[b].loop_end = end;
            }
            self.blocks[b].fwd = b as u32;
            self.blocks[b].next = next;
            if !self.blocks[b].live {
                continue;
            }
            match f.blocks[b].term {
                Term::Jump(BlockId(t)) if b != 0 && only_jumps(b) && (t as usize > b || !only_jumps(t as usize)) => {
                    self.blocks[b].fwd = self.blocks[t as usize].fwd.max(if (t as usize) < b { t } else { 0 });
                }
                Term::Panic { .. } | Term::Unreachable if b != 0 => self.blocks[b].cold = true,
                _ if self.tables.is_gone(b) => {}
                _ => next = b as u32,
            }
        }
        regular
    }

    /// Live intervals here are single ranges of positions. A local that is
    /// live into a loop must stay live to the loop's last jump back. If the
    /// first mention is inside the loop, then in a regular function there is a
    /// path from the entry to the loop header without a mention, so the local
    /// is unset there and cannot be live around the loop.
    fn scan_insts(&mut self, f: &IrFn, regular: bool) {
        self.vals.clear();
        self.vals.resize(
            f.insts.len(),
            Val { data: 0, uses: 0, rem: 0, home: NONE, kind: Kind::Const, reg: 0, hint: NO_REG, flags: 0 },
        );
        self.locals.clear();
        self.locals.resize(
            f.locals.len(),
            LocalInfo { lo: NONE, hi: 0, weight: 0, slot: NONE, cached: NONE, reg: NO_REG, hint: NO_REG, read: false },
        );
        self.order.clear();
        let mut next = [0, D0 as u8];
        for p in 0..f.param_count {
            let next = &mut next[f.locals[p as usize].is_float() as usize];
            let l = &mut self.locals[p as usize];
            l.lo = 0;
            l.weight = 1;
            l.hint = *next;
            self.params[p as usize] = *next;
            *next += 1;
            self.order.push(p);
            self.unset[p as usize / 64] &= !(1 << (p % 64));
        }
        if self.any_unset {
            for l in (f.param_count..f.locals.len() as u32).filter(|&l| self.unset[l as usize / 64] >> (l % 64) & 1 != 0) {
                self.locals[l as usize].lo = 0;
                self.order.push(l);
            }
        }
        // Nothing to find out if this is the second time, or if all are cleared.
        let words = if self.any_unset { 0 } else { self.unset.len() };
        self.set_before.clear();
        self.set_before.resize(words * f.blocks.len(), !0);
        self.set_now.clear();
        self.set_now.resize(words, 0);
        if words > 0 {
            self.set_before[..words].fill(0);
            // There are at most 16 parameters.
            self.set_before[0] = (1 << f.param_count) - 1;
        }
        self.calls.clear();
        self.loops.clear();
        self.crossing_weight = 0;
        self.out_words = 0;

        for (b, blk) in f.blocks.iter().enumerate() {
            let info = self.blocks[b];
            if !info.live {
                continue;
            }
            while self.loops.last().is_some_and(|l| l.end < info.pos) {
                self.loops.pop();
            }
            if regular && info.loop_end != 0 {
                self.loops.push(Loop { start: info.pos, end: info.loop_end });
            }
            let weight = if info.cold { 0 } else { 1 << (3 * blk.loop_depth.min(8)) };
            let mut last_call = 0;
            let mut print_args = 0;
            self.set_now.copy_from_slice(&self.set_before[b * words..][..words]);
            let table = self.tables.at(b).map(|t| self.tables.list[t].get);
            let end = if self.tables.is_gone(b) { blk.start } else { table.map_or(blk.end, |get| get + 1) };
            for i in blk.start..end {
                let pos = info.pos + (i - blk.start);
                let inst = &f.insts[i as usize];
                match *inst {
                    Inst::Const { ty, .. } => self.set_type(i, ty),
                    Inst::Checked => self.set_type(i, Ty::Bool),
                    Inst::Get(l) => {
                        self.set_type(i, f.locals[l.0 as usize]);
                        self.locals[l.0 as usize].read = true;
                        self.mention(l, pos, weight);
                        if words > 0 {
                            let (w, bit) = (l.0 as usize / 64, 1 << (l.0 % 64));
                            self.any_unset |= self.set_now[w] & bit == 0;
                            self.unset[w] |= !self.set_now[w] & bit;
                        }
                    }
                    Inst::Set(l, v) => {
                        self.count_use(v, last_call, weight);
                        self.mention(l, pos, weight);
                        if words > 0 {
                            self.set_now[l.0 as usize / 64] |= 1 << (l.0 % 64);
                        }
                        let local = &mut self.locals[l.0 as usize];
                        if local.hint == NO_REG && matches!(f.insts[v.0 as usize], Inst::Call { .. } | Inst::CallAt { .. }) {
                            local.hint = result(f.locals[l.0 as usize]) as u8;
                        }
                    }
                    Inst::Bin { ty, a, b, .. } => {
                        self.set_type(i, ty);
                        self.count_use(a, last_call, weight);
                        self.count_use(b, last_call, weight);
                    }
                    Inst::Format { a, buf, .. } | Inst::FormatFixed { a, buf, .. } => self.scan_args(f, &[buf, a], last_call, weight),
                    Inst::Cmp { a, b, .. }
                    | Inst::Bounds { index: a, len: b, .. }
                    | Inst::PrintBytes { addr: a, len: b }
                    | Inst::PanicBytes { addr: a, len: b, .. } => {
                        self.count_use(a, last_call, weight);
                        self.count_use(b, last_call, weight);
                    }
                    Inst::Not { a, .. } => self.count_use(a, last_call, weight),
                    Inst::Neg { ty, a, .. } | Inst::Cast { to: ty, a, .. } => {
                        self.set_type(i, ty);
                        self.count_use(a, last_call, weight);
                    }
                    Inst::Float { ty, a, .. } => {
                        self.set_type(i, ty);
                        self.count_use(a, last_call, weight);
                    }
                    Inst::Fma { ty, a, b, c } => {
                        self.set_type(i, ty);
                        self.count_use(a, last_call, weight);
                        self.count_use(b, last_call, weight);
                        self.count_use(c, last_call, weight);
                    }
                    Inst::Bit { op, ty, a } => {
                        let ret = match op {
                            BitOp::LeadingZeros | BitOp::TrailingZeros | BitOp::CountOnes => Ty::U32,
                            BitOp::SwapBytes | BitOp::ReverseBits => ty,
                        };
                        self.set_type(i, ret);
                        self.count_use(a, last_call, weight);
                    }
                    Inst::Rotate { ty, a, b, .. } | Inst::MulHi { ty, a, b } => {
                        self.set_type(i, ty);
                        self.count_use(a, last_call, weight);
                        self.count_use(b, last_call, weight);
                    }
                    Inst::Call { ref args, ret, .. } | Inst::CallAt { ref args, ret } => {
                        self.set_type(i, ret);
                        self.scan_args(f, args, last_call, weight);
                    }
                    Inst::Atomic { op, ty, ref args } => {
                        self.set_type(i, op.ret(ty));
                        self.scan_args(f, args, last_call, weight);
                    }
                    Inst::CallC { f: c, ref args } => {
                        self.set_type(i, c.sig().1);
                        self.scan_args(f, args, last_call, weight);
                    }
                    Inst::Load { ty, addr, .. } => {
                        self.set_type(i, ty);
                        self.count_use(addr, last_call, weight);
                        self.vals[addr.0 as usize].flags |= F_ADDRESS;
                    }
                    Inst::Store { addr, a, .. } => {
                        self.count_use(addr, last_call, weight);
                        self.count_use(a, last_call, weight);
                        self.vals[addr.0 as usize].flags |= F_ADDRESS;
                    }
                    Inst::Copy { to, from, size, .. } => {
                        for v in [to, from] {
                            self.count_use(v, last_call, weight);
                            if size <= MAX_INLINE_COPY {
                                self.vals[v.0 as usize].flags |= F_ADDRESS;
                            }
                        }
                    }
                    Inst::PrintStr(_) | Inst::SlotAddr(_) | Inst::StrAddr(_) | Inst::TableAddr(_) | Inst::FnAddr(_) => {}
                    Inst::PrintVal { a, .. } | Inst::PrintFixed { a, .. } => {
                        self.count_use(a, last_call, weight);
                        // An F64 for PrintVal needs no word, but one too many does no harm.
                        print_args += 1;
                        self.out_words = self.out_words.max(print_args.min(MAX_PRINT_ARGS));
                    }
                }
                if is_call(inst) {
                    self.calls.push(pos);
                    last_call = i;
                }
                if !is_print(inst) {
                    print_args = 0;
                }
            }
            match blk.term {
                _ if self.tables.is_gone(b) => {}
                Term::Branch { cond, .. } => self.count_use(table.map_or(cond, Value), last_call, weight),
                Term::Return(Some(v)) => {
                    self.count_use(v, last_call, weight);
                    self.hint(f, v, result(f.ret) as u8);
                }
                _ => {}
            }
            let (succ, n) = successors(&blk.term);
            for &t in &succ[..n] {
                for w in 0..words {
                    let (before, now) = (&mut self.set_before[t as usize * words + w], self.set_now[w]);
                    if t as usize > b {
                        *before &= now;
                    } else if *before & !now != 0 {
                        // The loop has a second way in, or this would be set.
                        self.any_unset = true;
                        self.unset[w] |= *before & !now;
                    }
                }
            }
        }
        if !regular {
            // One call position inside every interval stands for all calls.
            if !self.calls.is_empty() {
                self.calls.clear();
                self.calls.push(1);
            }
            for &l in &self.order {
                let l = &mut self.locals[l as usize];
                (l.lo, l.hi) = (0, NONE);
            }
        }
    }

    #[inline(always)]
    fn set_type(&mut self, i: u32, ty: Ty) {
        if ty.is_float() {
            self.vals[i as usize].flags |= F_FLOAT;
        }
    }

    fn scan_args(&mut self, f: &IrFn, args: &[Value], last_call: u32, weight: u32) {
        let mut next = [0, D0 as u8];
        for &a in args {
            self.count_use(a, last_call, weight);
            let next = &mut next[(self.vals[a.0 as usize].flags & F_FLOAT != 0) as usize];
            self.hint(f, a, *next);
            *next += 1;
        }
    }

    #[inline(always)]
    fn mention(&mut self, l: Local, pos: u32, weight: u32) {
        let x = &mut self.locals[l.0 as usize];
        if x.lo == NONE {
            x.lo = pos;
            self.order.push(l.0);
        }
        x.weight = x.weight.saturating_add(weight);
        let mut hi = pos;
        if self.loops.last().is_some_and(|l| l.start > x.lo) {
            let outermost = self.loops.partition_point(|l| l.start <= x.lo);
            hi = self.loops[outermost].end;
        }
        x.hi = x.hi.max(hi);
    }

    #[inline(always)]
    fn count_use(&mut self, v: Value, last_call: u32, weight: u32) {
        let x = &mut self.vals[v.0 as usize];
        x.uses += 1;
        if last_call > v.0 && x.flags & F_CROSSES_CALL == 0 {
            x.flags |= F_CROSSES_CALL;
            if x.flags & F_FLOAT == 0 {
                self.crossing_weight = self.crossing_weight.saturating_add(weight);
            }
        }
    }

    fn hint(&mut self, f: &IrFn, v: Value, reg: u8) {
        let x = &mut self.vals[v.0 as usize];
        if x.hint == NO_REG {
            x.hint = reg;
        }
        if let Inst::Get(l) = f.insts[v.0 as usize] {
            let l = &mut self.locals[l.0 as usize];
            if l.hint == NO_REG {
                l.hint = reg;
            }
        }
    }

    // ------------------------------------------------------------ Registers for locals

    fn allocate(&mut self, f: &IrFn) {
        let mut active = 0u64;
        let mut holder = [0u32; 64];
        let mut first_end = NONE;
        let mut used = 0u64;
        let mut next_call = 0;
        self.slot_count = self.out_words;

        for k in 0..self.order.len() {
            let id = self.order[k];
            let l = self.locals[id as usize];
            if !l.read {
                continue;
            }
            if first_end < l.lo {
                first_end = NONE;
                let mut rest = active;
                while rest != 0 {
                    let r = rest.trailing_zeros();
                    rest &= rest - 1;
                    let hi = self.locals[holder[r as usize] as usize].hi;
                    if hi < l.lo {
                        active &= !(1 << r);
                    } else {
                        first_end = first_end.min(hi);
                    }
                }
            }
            while next_call < self.calls.len() && self.calls[next_call] <= l.lo {
                next_call += 1;
            }
            let crosses = next_call < self.calls.len() && self.calls[next_call] < l.hi;
            let is_param = id < f.param_count;
            let file = if f.locals[id as usize].is_float() { D_FILE } else { X_FILE };

            let free = if crosses { 0 } else { LOCAL_CALLER & file & !active };
            let free_callee = used & ALL_CALLEE & file & !active;
            let new_callee = ALL_CALLEE & file & !used;
            let reg = if l.hint != NO_REG && free >> l.hint & 1 != 0 {
                l.hint as u32
            } else if free & !ARGUMENTS != 0 && !is_param {
                (free & !ARGUMENTS).trailing_zeros()
            } else if free != 0 && !is_param {
                63 - free.leading_zeros()
            } else if free_callee != 0 {
                free_callee.trailing_zeros()
            } else if new_callee != 0 && l.weight >= NEW_CALLEE_WEIGHT {
                new_callee.trailing_zeros()
            } else {
                // Take the register of the least used local, if it is used less.
                let mut candidates = active & file & if crosses { ALL_CALLEE } else { !0 };
                // Parameters arrive in argument registers, so they must not swap places there.
                if is_param {
                    candidates &= ALL_CALLEE;
                }
                let mut best = NONE;
                let mut least = l.weight;
                while candidates != 0 {
                    let r = candidates.trailing_zeros();
                    candidates &= candidates - 1;
                    let w = self.locals[holder[r as usize] as usize].weight;
                    if w < least {
                        (best, least) = (r, w);
                    }
                }
                if best != NONE {
                    self.to_slot(holder[best as usize]);
                }
                best
            };
            if reg == NONE {
                self.to_slot(id);
                continue;
            }
            active |= 1 << reg;
            used |= 1 << reg;
            holder[reg as usize] = id;
            first_end = first_end.min(l.hi);
            self.locals[id as usize].reg = reg as u8;
        }

        self.callee_used = used & ALL_CALLEE;
        self.pool = CALLER_SAVED & !used;
        self.spare = 0;
        if self.crossing_weight != 0 {
            // Registers are saved in pairs, so an odd count leaves a free one.
            let n = (self.callee_used & X_FILE).count_ones();
            let extra = if n & 1 == 1 { 1 } else if self.crossing_weight >= 8 { 2 } else { 0 };
            if n + extra <= CALLEE_COUNT {
                self.spare = ((1 << extra) - 1) << (FIRST_CALLEE + n);
                self.callee_used |= self.spare;
            }
        }
        self.first_spill = self.slot_count;
        self.free_slots.clear();
        self.slot_at.clear();
        if !f.slots.is_empty() {
            self.place_slots(&f.slots);
        }
    }

    /// Small slots come first, so that most offsets are short.
    fn place_slots(&mut self, slots: &[Slot]) {
        if slots.iter().map(|s| s.size as u64).sum::<u64>() > BIG_SLOTS {
            self.free_slots.extend((self.slot_count..self.slot_count + LOW_SPILLS).rev());
            self.slot_count += LOW_SPILLS;
        }
        self.slot_at.resize(slots.len(), 0);
        let mut at = self.slot_count as u64 * 8;
        for big in [false, true] {
            for (n, s) in slots.iter().enumerate().filter(|(_, s)| (s.size > 64) == big) {
                at = at.next_multiple_of(s.align as u64);
                self.slot_at[n] = at.min(MAX_FRAME) as u32;
                at += s.size as u64;
            }
        }
        self.slot_count = at.min(MAX_FRAME).div_ceil(8) as u32;
    }

    fn to_slot(&mut self, local: u32) {
        let l = &mut self.locals[local as usize];
        l.reg = NO_REG;
        l.slot = self.slot_count;
        self.slot_count += 1;
    }

    // ------------------------------------------------------------ Values

    fn root(&self, v: Value) -> u32 {
        let x = &self.vals[v.0 as usize];
        if x.kind == Kind::Alias { x.data as u32 } else { v.0 }
    }

    fn constant(&self, root: u32) -> Option<u64> {
        let x = &self.vals[root as usize];
        (x.kind == Kind::Const).then_some(x.data)
    }

    /// Starts tracking value `i`, not yet in a register.
    fn define(&mut self, i: u32, kind: Kind, data: u64) {
        let x = &mut self.vals[i as usize];
        x.kind = kind;
        x.data = data;
        x.rem = x.uses;
        x.home = NONE;
        x.flags &= F_SCANNED;
    }

    fn define_reg(&mut self, i: u32, reg: u32, clean: bool) {
        self.define(i, Kind::Reg, 0);
        let x = &mut self.vals[i as usize];
        x.reg = reg as u8;
        if clean {
            x.flags |= F_CLEAN;
        }
        if x.uses != 0 {
            self.own(i, reg);
        }
    }

    fn own(&mut self, root: u32, reg: u32) {
        self.vals[root as usize].kind = Kind::Reg;
        self.vals[root as usize].reg = reg as u8;
        self.owner.0[reg as usize] = root;
        self.occupied |= 1 << reg;
    }

    /// Makes `i` another name for `root`. Does not consume a use of `root`.
    fn alias(&mut self, i: u32, root: u32) {
        self.define(i, Kind::Alias, root as u64);
        self.vals[root as usize].rem += self.vals[i as usize].uses;
    }

    /// Consumes one use without reading the value.
    fn release(&mut self, root: u32) {
        self.vals[root as usize].rem -= 1;
        self.drop_if_done(root);
    }

    /// Consumes one use of a value that turns out not to be needed, and with it
    /// the operands of a folded one, which have not been used yet.
    fn discard(&mut self, root: u32) {
        self.release(root);
        let Val { kind, data, .. } = self.vals[root as usize];
        if matches!(kind, Kind::Shift | Kind::Mul | Kind::Addr) {
            self.release(data as u32);
        }
        let second = (data >> 32) as u32;
        if matches!(kind, Kind::Mul | Kind::Addr) && second != NONE {
            self.release(second);
        }
    }

    fn drop_if_done(&mut self, root: u32) {
        let x = &self.vals[root as usize];
        if x.rem != 0 {
            return;
        }
        if x.kind == Kind::Reg && self.owner.0[x.reg as usize] == root {
            self.occupied &= !(1 << x.reg);
        }
        if matches!(x.kind, Kind::Reg | Kind::Mem) && x.home != NONE && x.home >= self.first_spill {
            self.free_slots.push(x.home);
        }
    }

    /// Finds a register for a value, spilling another if necessary. Avoids
    /// registers the current instruction reads.
    fn pick(&mut self, root: u32) -> u32 {
        let Val { hint, flags, .. } = self.vals[root as usize];
        let busy = self.occupied | self.lock;
        let file = if flags & F_FLOAT != 0 { D_FILE } else { X_FILE };
        let free = self.pool & file & !busy;
        if flags & F_CROSSES_CALL != 0 {
            let spare = self.spare & file & !busy;
            if spare != 0 {
                return spare.trailing_zeros();
            }
        } else if hint != NO_REG && free >> hint & 1 != 0 {
            return hint as u32;
        }
        if free & !ARGUMENTS != 0 {
            return (free & !ARGUMENTS).trailing_zeros();
        }
        if free != 0 {
            return 63 - free.leading_zeros();
        }
        // Expressions are evaluated like a stack, so the oldest value is
        // usually needed last.
        let mut rest = self.pool & file & !self.lock;
        let mut victim = NONE;
        while rest != 0 {
            victim = victim.min(self.owner.0[rest.trailing_zeros() as usize]);
            rest &= rest - 1;
        }
        let reg = self.vals[victim as usize].reg as u32;
        self.spill(victim);
        reg
    }

    fn spill(&mut self, root: u32) {
        let x = self.vals[root as usize];
        if x.home == NONE {
            let slot = self.free_slots.pop().unwrap_or_else(|| {
                self.slot_count += 1;
                self.slot_count - 1
            });
            self.vals[root as usize].home = slot;
            self.store(x.reg as u32, slot);
        }
        self.vals[root as usize].kind = Kind::Mem;
        self.occupied &= !(1 << x.reg);
    }

    /// Clears `reg` for writing by moving away a value that is still needed.
    fn vacate(&mut self, reg: u32) {
        if self.occupied >> reg & 1 == 0 {
            return;
        }
        let v = self.owner.0[reg as usize];
        if self.vals[v as usize].home != NONE {
            self.spill(v);
        } else {
            let to = self.pick(v);
            self.copy_reg(to, reg);
            self.occupied &= !(1 << reg);
            self.own(v, to);
        }
    }

    /// Consumes one use of a value and returns a register holding it, which
    /// stays valid until the current instruction's `dst` is written. A constant
    /// is loaded into x17 or d31, so an instruction can have only one; an
    /// integer zero gives ZR.
    fn reg(&mut self, root: u32) -> u32 {
        let x = &mut self.vals[root as usize];
        x.rem -= 1;
        let x = *x;
        let r = match x.kind {
            Kind::Reg => x.reg as u32,
            Kind::Const if x.flags & F_FLOAT != 0 => {
                self.load_const(D31, x.data);
                return D31;
            }
            Kind::Const if x.data == 0 => return ZR,
            Kind::Const => {
                mov_imm(&mut self.code, X17, x.data);
                return X17;
            }
            Kind::Mem | Kind::Flags => {
                let r = self.pick(root);
                if x.kind == Kind::Mem {
                    self.load(r, x.home);
                } else {
                    self.push(cset(r, x.reg as u32));
                    self.vals[root as usize].flags |= F_CLEAN;
                    self.flags = NONE;
                }
                self.own(root, r);
                r
            }
            Kind::Slot | Kind::Str | Kind::Table | Kind::Func => {
                let r = self.pick(root);
                self.load_address(r, x.kind, x.data);
                self.own(root, r);
                r
            }
            Kind::Alias | Kind::Shift | Kind::Mul | Kind::IsZero | Kind::Addr => unreachable!("folded value used on its own"),
        };
        self.lock |= 1 << r;
        self.drop_if_done(root);
        r
    }

    /// Chooses the register for the result of instruction `i`. Operands must
    /// have been read with `reg` first; the result may overwrite them.
    fn dst(&mut self, f: &IrFn, i: u32, clean: bool) -> u32 {
        if self.vals[i as usize].uses == 1 {
            if i + 1 < self.end {
                if let Inst::Set(l, Value(v)) = f.insts[i as usize + 1]
                    && v == i
                    && self.locals[l.0 as usize].reg != NO_REG
                {
                    let r = self.locals[l.0 as usize].reg as u32;
                    self.vacate(r);
                    self.define_reg(i, r, clean);
                    return r;
                }
            } else if self.returned == i {
                let r = result(f.ret);
                self.define_reg(i, r, clean);
                return r;
            }
        }
        self.lock = 0;
        let r = self.pick(i);
        self.define_reg(i, r, clean);
        r
    }

    /// Call before emitting anything that changes the flags.
    fn save_flags(&mut self) {
        let v = std::mem::replace(&mut self.flags, NONE);
        if v != NONE && self.vals[v as usize].rem != 0 {
            let r = self.pick(v);
            self.push(cset(r, self.vals[v as usize].reg as u32));
            self.vals[v as usize].flags |= F_CLEAN;
            self.own(v, r);
        }
    }

    // ------------------------------------------------------------ Emission helpers

    #[inline(always)]
    fn push(&mut self, word: u32) {
        self.code.push(word);
    }

    fn here(&self) -> u32 {
        self.code.len() as u32
    }

    /// May overwrite x16.
    fn load(&mut self, reg: u32, slot: u32) {
        if reg >= D0 {
            self.access(Mem::float(3, true), reg - D0, SP, slot);
        } else {
            self.access(Mem::int(3, false, true), reg, SP, slot);
        }
    }

    /// May overwrite x16.
    fn store(&mut self, reg: u32, slot: u32) {
        if reg >= D0 {
            self.access(Mem::float(3, false), reg - D0, SP, slot);
        } else {
            self.access(Mem::int(3, false, false), reg, SP, slot);
        }
    }

    #[inline(always)]
    fn access(&mut self, m: Mem, t: u32, base: u32, slot: u32) {
        if let Some(word) = mem_imm(m, t, base, slot as i64 * 8) {
            self.push(word);
        } else {
            mov_imm(&mut self.code, X16, slot as u64 * 8);
            self.push(mem_reg(m, t, base, X16, false));
        }
    }

    /// Copies all of a register, within or between the two kinds.
    #[inline(always)]
    fn copy_reg(&mut self, to: u32, from: u32) {
        self.push(match (to >= D0, from >= D0) {
            (false, false) => mov(to, from),
            (true, true) => fp2(FMOV, to - D0, from - D0),
            (true, false) => fmov_dx(to - D0, from),
            (false, true) => fmov_xd(to, from - D0),
        });
    }

    /// May overwrite x17 when `reg` is a d register.
    fn load_const(&mut self, reg: u32, bits: u64) {
        if reg >= D0 {
            fmov_imm(&mut self.code, reg - D0, bits, X17);
        } else {
            mov_imm(&mut self.code, reg, bits);
        }
    }

    /// For a `Kind::Slot`, `Kind::Str`, `Kind::Table` or `Kind::Func`.
    fn load_address(&mut self, reg: u32, kind: Kind, data: u64) {
        if kind == Kind::Slot {
            self.add_offset(reg, SP, data as i64);
        } else {
            self.load_target(reg, match kind { Kind::Str => Target::Str(data as u32), Kind::Table => Target::Table(data as u32), _ => Target::Func(SymId(data as u32)) });
        }
    }

    /// to = base + off, where only the base may be sp. Overwrites nothing else,
    /// so `to` must not be `base` unless the offset has a short form.
    fn add_offset(&mut self, to: u32, base: u32, off: i64) {
        if let Some((imm, flip)) = signed_imm(off as u64, true) {
            self.push(if flip { sub_imm } else { add_imm }(true, to, base, imm));
        } else if (0..1 << 24).contains(&off) {
            self.push(add_imm(true, to, base, (off >> 12) as u32 | 1 << 12));
            self.push(add_imm(true, to, to, off as u32 & 0xFFF));
        } else {
            mov_imm(&mut self.code, to, off as u64);
            self.push(add_ext(to, base, to, 0));
        }
    }

    fn load_target(&mut self, reg: u32, target: Target) {
        let at = self.here();
        self.relocs.push(Reloc { at, kind: RelocKind::Page21, target });
        self.relocs.push(Reloc { at: at + 1, kind: RelocKind::PageOff12, target });
        self.push(adrp(reg));
        self.push(add_imm(true, reg, reg, 0));
    }

    fn branch_link(&mut self, target: Target) {
        self.relocs.push(Reloc { at: self.here(), kind: RelocKind::Branch26, target });
        self.push(BL);
    }

    /// Adds a string constant, reusing a recent equal one.
    fn string(&mut self, s: &[u8]) -> Target {
        Target::Str(self.string_index(s))
    }

    fn string_index(&mut self, s: &[u8]) -> u32 {
        let n = self.strs.len();
        for k in n.saturating_sub(4)..n {
            if self.strs[k] == s {
                return k as u32;
            }
        }
        self.strs.push(s.to_vec());
        n as u32
    }

    /// Emits a b.cond, cbz or cbnz with a target to be filled in. Returns the
    /// index of the word to patch.
    fn cond_branch(&mut self, word: u32) -> u32 {
        if self.far {
            let inverted = if word >> 24 == 0x54 { word ^ 1 } else { word ^ 1 << 24 };
            self.push(inverted | 2 << 5);
            self.push(B);
        } else {
            self.push(word);
        }
        self.here() - 1
    }

    fn trap_if(&mut self, word: u32, trap: u32, pos: Pos) {
        let at = self.cond_branch(word);
        self.stubs.push(Stub { at, target: 0, trap, pos });
    }

    /// For an instruction `i` that certainly panics. Code after it is dead but
    /// must still be consistent.
    fn trap_always(&mut self, i: u32, trap: u32, pos: Pos) {
        self.stubs.push(Stub { at: self.here(), target: 0, trap, pos });
        self.push(B);
        self.define(i, Kind::Const, 0);
    }

    // ------------------------------------------------------------ Blocks

    fn emit(&mut self, f: &IrFn) {
        self.code.clear();
        self.relocs.clear();
        self.callers.clear();
        self.strs.clear();
        self.fixes.clear();
        self.stubs.clear();
        self.pads.clear();
        self.trap_pads.clear();
        self.resumes.clear();
        self.bounds.clear();
        self.rets.clear();
        self.panics.clear();
        self.flags = NONE;
        self.table_at.clear();
        self.unfit = false;
        let past_entry = if self.unwinds { self.early = 0; None } else { self.early_return(f) };

        for p in 0..f.param_count as usize {
            let l = self.locals[p];
            let from = self.params[p];
            if l.reg != NO_REG {
                if l.reg != from {
                    self.copy_reg(l.reg as u32, from as u32);
                }
            } else if l.slot != NONE {
                self.store(from as u32, l.slot);
            }
        }
        if self.any_unset {
            for l in f.param_count..f.locals.len() as u32 {
                let x = self.locals[l as usize];
                if self.unset[l as usize / 64] >> (l % 64) & 1 == 0 || !x.read {
                    continue;
                }
                if x.reg != NO_REG { self.load_const(x.reg as u32, 0) } else { self.store(ZR, x.slot) }
            }
        }

        let mut late = false;
        for b in 0..f.blocks.len() {
            let info = &self.blocks[b];
            if b == 0 && let Some(t) = past_entry {
                if t != info.next {
                    self.goto(t);
                }
                continue;
            }
            if self.tables.is_gone(b) { continue }
            if info.live && !info.cold && info.fwd == b as u32 {
                self.block(f, b, info.next);
            } else {
                late |= info.live && info.cold;
            }
        }
        if late {
            // Cold blocks that may still need spill slots, and so may change
            // the frame, have to come before the epilogue.
            for b in 0..f.blocks.len() {
                if self.blocks[b].live && self.blocks[b].cold && f.blocks[b].start != f.blocks[b].end {
                    self.block(f, b, NONE);
                }
            }
        }
        self.epilogue();
        if late {
            for b in 0..f.blocks.len() {
                if self.blocks[b].live && self.blocks[b].cold && f.blocks[b].start == f.blocks[b].end {
                    self.block(f, b, NONE);
                }
            }
        }
        self.trap_stubs();
        self.table_words();
    }

    /// If the entry block only decides whether to return at once, as the base
    /// case of a recursion does, emits that before the prologue so that this
    /// path needs no frame. Returns the block to continue with otherwise.
    fn early_return(&mut self, f: &IrFn) -> Option<u32> {
        self.early = 0;
        let entry = &f.blocks[0];
        let Term::Branch { cond, then, els } = entry.term else { return None };
        if self.calls.is_empty() && self.callee_used == 0 || self.blocks[0].loop_end != 0 || self.tables.at(0).is_some() {
            return None;
        }
        // Parameters are still where they arrived, and nothing else is set.
        // `finish` relies on there being no relocations.
        let suits = |b: &Block| {
            b.end - b.start <= MAX_EARLY_BLOCK
                && f.insts[b.start as usize..b.end as usize].iter().all(|i| match i {
                    Inst::Get(l) => l.0 < f.param_count,
                    Inst::Set(..) | Inst::SlotAddr(_) | Inst::StrAddr(_) | Inst::TableAddr(_) | Inst::FnAddr(_) => false,
                    i => !is_call(i),
                })
        };
        let returns = |b: u32| matches!(f.blocks[b as usize].term, Term::Return(_)) && suits(&f.blocks[b as usize]);
        let (t, e) = (self.blocks[then.0 as usize].fwd, self.blocks[els.0 as usize].fwd);
        if t == e || !suits(entry) {
            return None;
        }
        let (ret, other) = if returns(t) {
            (t, e)
        } else if returns(e) {
            (e, t)
        } else {
            return None;
        };

        let (pool, spare) = (self.pool, self.spare);
        (self.pool, self.spare) = (CALLER_SAVED, 0);
        let mut regs = [NO_REG; 16];
        for p in 0..f.param_count as usize {
            self.pool &= !(1 << self.params[p]);
            regs[p] = std::mem::replace(&mut self.locals[p].reg, self.params[p]);
        }
        self.body(f, 0);
        if let Some((word, inverted)) = self.condition(cond) {
            let at = self.cond_branch(if ret == t { inverted } else { word });
            self.body(f, ret as usize);
            if let Term::Return(Some(v)) = f.blocks[ret as usize].term {
                let v = self.root(v);
                self.move_to(result(f.ret), v);
            }
            self.push(RET);
            let here = self.here();
            patch(&mut self.code, at, here);
        } else {
            // A constant condition. Start over; this is not worth a case here.
            self.code.clear();
            self.stubs.clear();
        }
        debug_assert_eq!(self.occupied, 0);
        for p in 0..f.param_count as usize {
            self.locals[p].reg = regs[p];
        }
        (self.pool, self.spare) = (pool, spare);
        if self.code.is_empty() {
            return None;
        }
        self.early = self.here();
        if self.blocks[ret as usize].preds == 1 && [then.0, els.0].contains(&ret) {
            // Nothing else goes there.
            self.blocks[ret as usize].live = false;
            if self.blocks[0].next == ret {
                self.blocks[0].next = self.blocks[ret as usize].next;
            }
        }
        Some(other)
    }

    fn block(&mut self, f: &IrFn, b: usize, next: u32) {
        self.blocks[b].label = self.here();
        self.body(f, b);
        let mut from = b;
        let mut term = &f.blocks[b].term;
        if let Term::Jump(BlockId(t)) = *term {
            let t = self.blocks[t as usize].fwd;
            if t == next {
                return;
            }
            // Repeat a short loop condition here rather than jump back to it.
            let header = &f.blocks[t as usize];
            if t as usize <= b
                && header.end - header.start <= MAX_HEADER_COPY
                && matches!(header.term, Term::Branch { .. })
                && self.tables.at(t as usize).is_none()
                && !f.insts[header.start as usize..header.end as usize].iter().any(is_call)
            {
                from = t as usize;
                term = &header.term;
                self.body(f, from);
            } else {
                self.goto(t);
                return;
            }
        }
        match *term {
            Term::Jump(_) => unreachable!(),
            Term::Branch { cond, then, els } if matches!(f.insts[cond.0 as usize], Inst::CallC { f: CFn::Landing, .. }) => {
                let pad = self.blocks[then.0 as usize].fwd;
                let (start, first_stub) = self.begin;
                for (pc, _) in Platform::MacArm64.unwind_sites(&self.code[start as usize..], 0) {
                    self.pads.push((start + pc / 4, pad));
                }
                for k in first_stub..self.stubs.len() { self.trap_pads.push((k, pad)) }
                let to = self.blocks[els.0 as usize].fwd;
                if to != next { self.goto(to) }
            }
            Term::Branch { cond, then, els } => match self.tables.at(from) {
                Some(t) => self.table_jump(t),
                None => self.branch(cond, then, els, next),
            },
            Term::Return(v) => {
                if let Some(v) = v {
                    let v = self.root(v);
                    self.move_to(result(f.ret), v);
                }
                self.rets.push(self.here());
                self.push(RET);
            }
            Term::Panic { msg, pos } => {
                let s = self.string(f.strs[msg as usize].as_bytes());
                self.load_target(0, s);
                self.panic_at(pos);
            }
            Term::Unreachable => self.push(brk(1)),
        }
        debug_assert_eq!(self.occupied, 0, "values left over after block {from}");
        self.occupied = 0;
    }

    fn goto(&mut self, block: u32) {
        self.fixes.push(Fix { at: self.here(), block });
        self.push(B);
    }

    /// Consumes a condition. Returns an instruction that branches when it
    /// holds and one that branches when it does not, or None for a constant.
    fn condition(&mut self, cond: Value) -> Option<(u32, u32)> {
        let cond = self.root(cond);
        let x = self.vals[cond as usize];
        Some(match x.kind {
            Kind::Const => {
                self.release(cond);
                return None;
            }
            Kind::Flags => {
                self.release(cond);
                (b_cond(x.reg as u32), b_cond(x.reg as u32 ^ 1))
            }
            Kind::IsZero => {
                self.release(cond);
                let r = self.reg(x.data as u32);
                let word = if x.flags & F_NONZERO != 0 { cbnz } else { cbz }(x.flags & F_64 != 0, r);
                (word, word ^ 1 << 24)
            }
            _ => {
                let r = self.reg(cond);
                (cbnz(false, r), cbz(false, r))
            }
        })
    }

    fn branch(&mut self, cond: Value, then: BlockId, els: BlockId, next: u32) {
        let then = self.blocks[then.0 as usize].fwd;
        let els = self.blocks[els.0 as usize].fwd;
        let root = self.root(cond);
        let constant = self.constant(root);
        let Some((word, inverted)) = self.condition(cond) else {
            let to = if constant != Some(0) { then } else { els };
            if to != next {
                self.goto(to);
            }
            return;
        };
        if then == els {
            if then != next {
                self.goto(then);
            }
        } else if then == next {
            let at = self.cond_branch(inverted);
            self.fixes.push(Fix { at, block: els });
        } else {
            let at = self.cond_branch(word);
            self.fixes.push(Fix { at, block: then });
            if els != next {
                self.goto(els);
            }
        }
    }

    fn table_jump(&mut self, n: usize) {
        let t = &self.tables.list[n];
        let (x, bits, from, round, last, other) = (t.ty.bits() == 64, t.ty.bits(), t.first(), t.is_round(), t.plan.to.len() as u32 - 1, t.plan.other);
        let v = self.root(Value(t.get));
        self.lock = 0;
        let mut r = self.reg(v);
        // A constant: 31 is sp in what follows, and x17 is needed.
        if r == ZR || r == X17 { self.push(mov(X16, r)); r = X16 }
        if from != 0 {
            let less = if x { from.wrapping_neg() } else { (from as u32).wrapping_neg() as u64 };
            if from < 4096 { self.push(sub_imm(x, X16, r, from as u32)) }
            else if less < 4096 { self.push(add_imm(x, X16, r, less as u32)) }
            else {
                mov_imm(&mut self.code, X17, from);
                self.push(shifted(SUB, x, X16, r, X17, LSL, 0));
            }
            r = X16;
        }
        if round && bits < 32 { self.push(ext(false, bits, X16, r)); r = X16 }
        if last < 4096 { self.push(subs_imm(x, ZR, r, last)) } else {
            mov_imm(&mut self.code, X17, last as u64);
            self.push(shifted(SUBS, x, ZR, r, X17, LSL, 0));
        }
        let at = self.cond_branch(b_cond(HI));
        self.fixes.push(Fix { at, block: self.blocks[other.0 as usize].fwd });
        self.table_at.push((self.here(), n));
        self.push(adr(X17));
        self.push(if self.wide { ldrsw_index(X16, X17, r) } else { ldrsh_index(X16, X17, r) });
        self.push(shifted(ADD, true, X17, X17, X16, LSL, 2));
        self.push(br(X17));
    }

    /// The tables, after the code: how many words from the table to go.
    fn table_words(&mut self) {
        for (at, n) in std::mem::take(&mut self.table_at) {
            let here = self.here();
            self.unfit |= here - at >= 1 << 18;
            self.code[at as usize] |= (here - at & 0x3FFFF) << 5;
            for two in self.tables.list[n].plan.to.chunks(if self.wide { 1 } else { 2 }) {
                let mut word = 0;
                for (k, b) in two.iter().enumerate() {
                    let to = self.blocks[self.blocks[b.0 as usize].fwd as usize].label as i32 - here as i32;
                    if self.wide { word = to as u32; break }
                    self.unfit |= to < i16::MIN as i32;
                    word |= (to as u32 & 0xFFFF) << (16 * k);
                }
                self.code.push(word);
            }
        }
    }

    /// Consumes one use of a value and writes it to a register whose own
    /// value is no longer needed.
    fn move_to(&mut self, reg: u32, root: u32) {
        self.vals[root as usize].rem -= 1;
        let x = self.vals[root as usize];
        match x.kind {
            Kind::Reg => {
                if x.reg as u32 != reg {
                    self.copy_reg(reg, x.reg as u32);
                }
            }
            Kind::Const => self.load_const(reg, x.data),
            Kind::Slot | Kind::Str | Kind::Table | Kind::Func => self.load_address(reg, x.kind, x.data),
            Kind::Mem => self.load(reg, x.home),
            Kind::Flags => self.push(cset(reg, x.reg as u32)),
            _ => unreachable!("folded value used on its own"),
        }
        self.drop_if_done(root);
    }

    // ------------------------------------------------------------ Instructions

    /// Emits the instructions of a block, without its terminator.
    fn body(&mut self, f: &IrFn, b: usize) {
        let blk = &f.blocks[b];
        self.begin = (self.here(), self.stubs.len());
        self.end = self.tables.at(b).map_or(blk.end, |t| self.tables.list[t].get + 1);
        self.returned = if let Term::Return(Some(v)) = blk.term { v.0 } else { NONE };
        self.branched_on = if let Term::Branch { cond, .. } = blk.term { cond.0 } else { NONE };
        self.flags = NONE;
        let mut i = blk.start;
        while i < self.end {
            self.lock = 0;
            let unused = self.vals[i as usize].uses == 0;
            match f.insts[i as usize] {
                Inst::Const { ty, bits } => self.define(i, Kind::Const, canon(ty, bits)),
                Inst::Checked => self.define(i, Kind::Const, 1),
                Inst::Get(l) => {
                    if !unused {
                        self.get(f, i, l);
                    }
                }
                Inst::Set(l, v) => self.set(l, v),
                Inst::Bin { op, ty, a, b, trap, pos } => self.bin(f, i, op, ty, a, b, trap, pos),
                Inst::Cmp { op, ty, a, b } => self.cmp(i, op, ty, a, b),
                Inst::Not { ty, a } => self.not(f, i, ty, a),
                Inst::Neg { ty, a, trap, pos } => self.neg(f, i, ty, a, trap, pos),
                Inst::Cast { from, to, a } => self.cast(f, i, from, to, a),
                Inst::Call { callee, ref args, ret, caller } => {
                    self.save_flags();
                    self.arguments(0, args);
                    self.branch_link(Target::Func(callee));
                    if caller != Pos::default() && caller != Pos::LIBRARY {
                        self.callers.push(Caller { at: self.here() * 4, func: f.sym, pos: caller });
                    }
                    self.returned(i, ret);
                }
                Inst::CallAt { ref args, ret } => {
                    self.save_flags();
                    self.arguments(0, args);
                    // After the integers before it.
                    let at = args.iter().filter(|a| self.vals[self.root(**a) as usize].flags & F_FLOAT == 0).count() as u32 - 1;
                    self.push(BLR | at << 5);
                    self.returned(i, ret);
                }
                Inst::FnAddr(s) => self.define(i, Kind::Func, s.0 as u64),
                Inst::Atomic { op, ty, ref args } => {
                    let order = |i: usize| match args.get(i).map(|v| &f.insts[v.0 as usize]) {
                        Some(Inst::Const { bits, .. }) => *bits, _ => 4,
                    };
                    self.save_flags();
                    self.arguments(0, args);
                    crate::atomic::emit(&mut self.code, self.lse, op, ty, order(op.inputs()), order(op.inputs() + 1));
                    self.returned(i, op.ret(ty));
                }
                Inst::CallC { f: CFn::Landing, .. } => {}
                Inst::CallC { f: CFn::Resume, .. } => { self.resumes.push(self.here()); self.push(B) }
                Inst::CallC { f: c, ref args } => {
                    let target = match c {
                        CFn::Abort => Target::Runtime(Runtime::Abort),
                        CFn::Attempt => Target::Runtime(Runtime::Attempt),
                        CFn::Exit if pon_ir::threads() => Target::Runtime(Runtime::End),
                        CFn::Block => Target::Runtime(Runtime::Block),
                        c => Target::Import(Import::C(c)),
                    };
                    self.call(i, target, args, c.sig().1);
                }
                Inst::Float { op, ty, a } => self.float_op(f, i, op, ty, a),
                Inst::Fma { ty, a, b, c } => self.fma_op(f, i, ty, a, b, c),
                Inst::Bit { op, ty, a } => self.bit_op(f, i, op, ty, a),
                Inst::Rotate { left, ty, a, b } => self.rotate_op(f, i, left, ty, a, b),
                Inst::MulHi { ty, a, b } => self.mul_hi_op(f, i, ty, a, b),
                Inst::SlotAddr(s) => self.define(i, Kind::Slot, self.slot_at[s.0 as usize] as u64),
                Inst::StrAddr(s) => {
                    if !unused {
                        let s = self.string_index(f.strs[s as usize].as_bytes());
                        self.define(i, Kind::Str, s as u64);
                    }
                }
                Inst::TableAddr(n) => self.define(i, Kind::Table, n as u64),
                Inst::Load { ty, addr, off } => self.load_from(f, i, ty, addr, off),
                Inst::Store { ty, addr, off, a } => self.store_to(ty, addr, off, a),
                Inst::Copy { to, from, size, .. } => self.copy(to, from, size),
                Inst::Bounds { index, len, pos } => self.check_bounds(index, len, pos),
                Inst::Format { ty, a, debug, buf } => self.format(i, ty, a, buf, format_mode(ty, debug)),
                Inst::FormatFixed { a, digits, buf } => self.format(i, Ty::F64, a, buf, FORMAT_FIXED + digits),
                Inst::PanicBytes { addr, len, pos } => {
                    self.save_flags();
                    self.arguments(4, &[addr, len]);
                    self.position(pos);
                    self.load_target(3, Target::FnLine);
                    self.branch_link(Target::Runtime(Runtime::PanicBytes));
                }
                Inst::PrintStr(_) | Inst::PrintVal { .. } | Inst::PrintFixed { .. } | Inst::PrintBytes { .. } => {
                    i = self.prints(f, i);
                    continue;
                }
            }
            i += 1;
        }
        self.lock = 0;
    }

    fn get(&mut self, f: &IrFn, i: u32, l: Local) {
        let local = self.locals[l.0 as usize];
        let clean = is_clean(f.locals[l.0 as usize]);
        if local.reg != NO_REG {
            let r = local.reg as u32;
            if self.occupied >> r & 1 != 0 {
                self.alias(i, self.owner.0[r as usize]);
            } else {
                self.define_reg(i, r, clean);
            }
        } else if self.is_cached(&local) {
            self.alias(i, local.cached);
        } else {
            self.define(i, Kind::Mem, 0);
            let x = &mut self.vals[i as usize];
            x.home = local.slot;
            if clean {
                x.flags |= F_CLEAN;
            }
            self.locals[l.0 as usize].cached = i;
        }
    }

    fn is_cached(&self, l: &LocalInfo) -> bool {
        l.cached != NONE && {
            let x = &self.vals[l.cached as usize];
            x.rem != 0 && x.home == l.slot && matches!(x.kind, Kind::Reg | Kind::Mem)
        }
    }

    fn set(&mut self, l: Local, v: Value) {
        let v = self.root(v);
        let local = self.locals[l.0 as usize];
        if !local.read {
            self.release(v);
        } else if local.reg != NO_REG {
            let r = local.reg as u32;
            let x = self.vals[v as usize];
            if x.kind == Kind::Reg && x.reg as u32 == r {
                self.release(v);
                return;
            }
            self.vacate(r);
            self.move_to(r, v);
        } else {
            if self.is_cached(&local) {
                if local.cached == v {
                    self.release(v);
                    return;
                }
                // Something still needs the old contents of the slot.
                let old = local.cached;
                if self.vals[old as usize].kind == Kind::Mem {
                    let r = self.pick(old);
                    self.load(r, local.slot);
                    self.own(old, r);
                }
                self.vals[old as usize].home = NONE;
            }
            let r = self.reg(v);
            self.store(r, local.slot);
            let x = &mut self.vals[v as usize];
            if x.rem != 0 && x.kind == Kind::Reg && x.home == NONE {
                x.home = local.slot;
                self.locals[l.0 as usize].cached = v;
            }
        }
    }

    /// Whether value `i`, a multiplication or a shift by a constant, can be
    /// folded into the only instruction that uses it.
    /// `has_const`: whether that would need a register for a constant.
    fn folds(&self, f: &IrFn, i: u32, is_mul: bool, has_const: bool, bits: u32) -> bool {
        if self.vals[i as usize].uses != 1 {
            return false;
        }
        let mut j = i + 1;
        if j < self.end && matches!(f.insts[j as usize], Inst::Get(_) | Inst::Const { .. }) {
            j += 1;
        }
        if j >= self.end {
            return false;
        }
        let Inst::Bin { op, ty, a, b, trap, .. } = f.insts[j as usize] else { return false };
        // Two constants would not fit in the scratch register.
        let other = if a.0 == i { b } else { a };
        let other_is_const = matches!(f.insts[other.0 as usize], Inst::Const { .. })
            || other.0 < i && self.constant(self.root(other)).is_some();
        ty.bits() == bits
            && !(has_const && other_is_const)
            && (a.0 == i || b.0 == i)
            && match op {
                BinOp::Add => !(is_mul && trap),
                BinOp::Sub => b.0 == i && !(is_mul && trap),
                BinOp::And | BinOp::Or | BinOp::Xor => !is_mul,
                _ => false,
            }
    }

    #[allow(clippy::too_many_arguments)]
    fn bin(&mut self, f: &IrFn, i: u32, op: BinOp, ty: Ty, a: Value, b: Value, trap: bool, pos: Pos) {
        use BinOp::*;
        let x = ty.bits() == 64;
        let (mut a, mut b) = (self.root(a), self.root(b));
        if ty.is_float() {
            return self.float_bin(f, i, op, ty, a, b);
        }
        if let (Some(p), Some(q)) = (self.constant(a), self.constant(b)) {
            self.release(a);
            self.release(b);
            match fold(op, ty, p, q, trap) {
                Ok(v) => self.define(i, Kind::Const, v),
                Err(t) => self.trap_always(i, t, pos),
            }
            return;
        }
        if self.vals[i as usize].uses == 0 && !trap && !matches!(op, Div | Rem) {
            self.discard(a);
            self.discard(b);
            return;
        }
        // Constants and folded values go on the right where possible.
        if matches!(op, Add | Mul | And | Or | Xor)
            && (self.constant(a).is_some() && !matches!(self.vals[b as usize].kind, Kind::Shift | Kind::Mul)
                || matches!(self.vals[a as usize].kind, Kind::Shift | Kind::Mul))
        {
            std::mem::swap(&mut a, &mut b);
        }
        match op {
            Add if x && !trap && self.address(i, a, b) => {}
            Add | Sub => self.add_sub(f, i, op == Add, ty, a, b, trap, pos),
            Mul => self.mul(f, i, ty, a, b, trap, pos),
            Div | Rem => self.div_rem(f, i, op == Div, ty, a, b, pos),
            Shl | Shr => {
                let kind = if op == Shl { LSL } else if ty.is_signed() { ASR } else { LSR };
                let number = if op == Shl { T_SHL } else { T_SHR };
                let bits = ty.bits();
                if let Some(by) = self.constant(b) {
                    self.release(b);
                    if trap && by >= bits as u64 {
                        self.release(a);
                        self.trap_always(i, number, pos);
                        return;
                    }
                    let by = by as u32 & (bits - 1);
                    if bits >= 32 && self.folds(f, i, false, false, bits) {
                        self.define(i, Kind::Shift, a as u64 | (by as u64) << 32 | (kind as u64) << 40);
                        return;
                    }
                    let n = self.reg(a);
                    let d = self.dst(f, i, !x);
                    self.push(shift_imm(kind, x, d, n, by));
                    if bits < 32 && op == Shl {
                        self.wrap(ty, d);
                    }
                } else {
                    if trap {
                        self.save_flags();
                    }
                    let n = self.reg(a);
                    let mut m = self.reg(b);
                    if trap {
                        self.push(subs_imm(true, ZR, m, bits));
                        self.trap_if(b_cond(HS), number, pos);
                    }
                    let d = self.dst(f, i, !x);
                    if bits < 32 && !trap {
                        // The machine takes the amount modulo 32 only.
                        self.push(logic_imm(AND, false, X16, m, bitmask(bits as u64 - 1, false).unwrap()));
                        m = X16;
                    }
                    self.push(shift_reg(kind, x, d, n, m));
                    if bits < 32 && op == Shl {
                        self.wrap(ty, d);
                    }
                }
            }
            And | Or | Xor => {
                let opcode = match op {
                    And => AND,
                    Or => ORR,
                    _ => EOR,
                };
                if let Some(field) = self.constant(b).and_then(|c| bitmask(c, x)) {
                    self.release(b);
                    let n = self.reg(a);
                    let d = self.dst(f, i, !x);
                    self.push(logic_imm(opcode, x, d, n, field));
                } else {
                    self.three_reg(f, i, opcode, x, a, b);
                }
            }
        }
    }

    /// d = a op b, where b may be a folded shift.
    fn three_reg(&mut self, f: &IrFn, i: u32, opcode: u32, x: bool, a: u32, b: u32) {
        let n = self.reg(a);
        let folded = self.vals[b as usize];
        let (m, kind, by) = if folded.kind == Kind::Shift {
            self.release(b);
            (self.reg(folded.data as u32), (folded.data >> 40) as u32, (folded.data >> 32) as u32 & 63)
        } else {
            (self.reg(b), LSL, 0)
        };
        let d = self.dst(f, i, !x);
        self.push(shifted(opcode, x, d, n, m, kind, by));
    }

    #[allow(clippy::too_many_arguments)]
    fn add_sub(&mut self, f: &IrFn, i: u32, add: bool, ty: Ty, a: u32, b: u32, trap: bool, pos: Pos) {
        let x = ty.bits() == 64;
        if trap {
            self.save_flags();
        }
        let number = if add { T_ADD } else { T_SUB };
        if ty.bits() < 32 {
            if let Some((imm, flip)) = self.constant(b).and_then(|c| signed_imm(c, false)) {
                self.release(b);
                let n = self.reg(a);
                let d = self.dst(f, i, true);
                self.push(if add != flip { add_imm } else { sub_imm }(false, d, n, imm));
            } else {
                self.three_reg(f, i, if add { ADD } else { SUB }, false, a, b);
            }
            self.narrow(i, ty, trap, number, pos);
            return;
        }
        let folded = self.vals[b as usize];
        if folded.kind == Kind::Mul {
            self.release(b);
            let addend = self.reg(a);
            let n = self.reg(folded.data as u32);
            let m = self.reg((folded.data >> 32) as u32);
            let d = self.dst(f, i, !x);
            self.push(if add { madd } else { msub }(x, d, n, m, addend));
            return;
        }
        if let Some((imm, flip)) = self.constant(b).and_then(|c| signed_imm(c, x)) {
            self.release(b);
            let n = self.reg(a);
            let d = self.dst(f, i, !x);
            self.push(match (add != flip, trap) {
                (true, false) => add_imm,
                (true, true) => adds_imm,
                (false, false) => sub_imm,
                (false, true) => subs_imm,
            }(x, d, n, imm));
        } else {
            let opcode = match (add, trap) {
                (true, false) => ADD,
                (true, true) => ADDS,
                (false, false) => SUB,
                (false, true) => SUBS,
            };
            self.three_reg(f, i, opcode, x, a, b);
        }
        if trap {
            let cond = if ty.is_signed() { VS } else if add { HS } else { LO };
            self.trap_if(b_cond(cond), number, pos);
        }
    }

    /// Reduces a register to what it holds for a value of a type below 32 bits.
    fn wrap(&mut self, ty: Ty, d: u32) {
        self.push(ext(ty.is_signed(), ty.bits(), d, d));
    }

    /// Finishes result `i` of an operation of a type below 32 bits, computed
    /// in 32 bits without loss: panics if it does not fit, or wraps it.
    fn narrow(&mut self, i: u32, ty: Ty, trap: bool, number: u32, pos: Pos) {
        let d = self.vals[i as usize].reg as u32;
        if trap {
            self.push(cmp_ext(ty.is_signed(), ty.bits(), d, d));
            self.trap_if(b_cond(NE), number, pos);
        } else {
            self.wrap(ty, d);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn mul(&mut self, f: &IrFn, i: u32, ty: Ty, a: u32, b: u32, trap: bool, pos: Pos) {
        let x = ty.bits() == 64;
        let factor = self.constant(b);
        if ty.bits() < 32 {
            if trap {
                self.save_flags();
            }
            let n = self.reg(a);
            let m = self.reg(b);
            let d = self.dst(f, i, true);
            self.push(madd(false, d, n, m, ZR));
            self.narrow(i, ty, trap, T_MUL, pos);
            return;
        }
        if !trap {
            if let Some(c) = factor.filter(|c| c.is_power_of_two()) {
                self.release(b);
                let by = c.trailing_zeros();
                if self.folds(f, i, false, false, ty.bits()) {
                    self.define(i, Kind::Shift, a as u64 | (by as u64) << 32 | (LSL as u64) << 40);
                    return;
                }
                let n = self.reg(a);
                let d = self.dst(f, i, !x);
                self.push(shift_imm(LSL, x, d, n, by));
            } else if self.folds(f, i, true, factor.is_some(), ty.bits()) {
                self.define(i, Kind::Mul, a as u64 | (b as u64) << 32);
            } else {
                let n = self.reg(a);
                let m = self.reg(b);
                let d = self.dst(f, i, !x);
                self.push(madd(x, d, n, m, ZR));
            }
            return;
        }
        if ty.is_signed() || factor == Some(2) {
            self.save_flags();
        }
        if factor == Some(2) {
            self.release(b);
            let n = self.reg(a);
            let d = self.dst(f, i, !x);
            self.push(shifted(ADDS, x, d, n, n, LSL, 0));
            self.trap_if(b_cond(if ty.is_signed() { VS } else { HS }), T_MUL, pos);
            return;
        }
        let n = self.reg(a);
        let m = self.reg(b);
        let overflow = match (x, ty.is_signed()) {
            (false, true) => {
                let d = self.dst(f, i, false);
                self.push(smull(d, n, m));
                self.push(cmp_sxtw(d, d));
                b_cond(NE)
            }
            (false, false) => {
                let d = self.dst(f, i, true);
                self.push(umull(d, n, m));
                self.push(shift_imm(LSR, true, X16, d, 32));
                cbnz(true, X16)
            }
            (true, signed) => {
                // `dst` may move a value into or out of place, so it comes
                // before the first half of the product is computed.
                let d = self.dst(f, i, false);
                self.push(if signed { smulh } else { umulh }(X16, n, m));
                self.push(madd(true, d, n, m, ZR));
                if signed {
                    self.push(shifted(SUBS, true, ZR, X16, d, ASR, 63));
                    b_cond(NE)
                } else {
                    cbnz(true, X16)
                }
            }
        };
        self.trap_if(overflow, T_MUL, pos);
    }

    #[allow(clippy::too_many_arguments)]
    fn div_rem(&mut self, f: &IrFn, i: u32, div: bool, ty: Ty, a: u32, b: u32, pos: Pos) {
        let x = ty.bits() == 64;
        let signed = ty.is_signed();
        let (by_zero, overflow) = if div { (T_DIV_ZERO, T_DIV) } else { (T_REM_ZERO, T_REM) };
        let divisor = self.constant(b);
        if divisor == Some(0) {
            self.release(a);
            self.release(b);
            self.trap_always(i, by_zero, pos);
            return;
        }
        if signed {
            self.save_flags();
        }
        if let Some(c) = divisor.filter(|&c| c.is_power_of_two() && c != 1 && !(signed && c >> (ty.bits() - 1) != 0)) {
            self.release(b);
            let n = self.reg(a);
            let k = c.trailing_zeros();
            let mask = bitmask(c - 1, x).unwrap();
            let d = self.dst(f, i, !x);
            match (div, signed) {
                (true, false) => self.push(shift_imm(LSR, x, d, n, k)),
                (false, false) => self.push(logic_imm(AND, x, d, n, mask)),
                (true, true) => {
                    // Round towards zero: add 2^k - 1 to negative numbers.
                    let width = ty.bits().max(32);
                    let sign = if k == 1 {
                        n
                    } else {
                        self.push(shift_imm(ASR, x, X16, n, width - 1));
                        X16
                    };
                    self.push(shifted(ADD, x, X16, n, sign, LSR, width - k));
                    self.push(shift_imm(ASR, x, d, X16, k));
                }
                (false, true) => {
                    self.push(shifted(SUBS, x, X16, ZR, n, LSL, 0));
                    self.push(logic_imm(AND, x, X17, n, mask));
                    self.push(logic_imm(AND, x, X16, X16, mask));
                    self.push(csneg(x, d, X17, X16, MI));
                }
            }
            return;
        }
        let min = canon(ty, 1 << (ty.bits() - 1));
        let dividend = self.constant(a);
        let n = self.reg(a);
        let m = self.reg(b);
        if divisor.is_none() {
            self.trap_if(cbz(x, m), by_zero, pos);
        }
        let may_overflow = signed && dividend.is_none_or(|c| c == min) && divisor.is_none_or(|c| c == canon(ty, !0));
        if may_overflow && ty.bits() < 32 {
            // The quotient has room in 32 bits, and shows it afterwards.
            let d = self.dst(f, i, true);
            let q = if div { d } else { X16 };
            self.push(sdiv(false, q, n, m));
            self.push(cmp_ext(true, ty.bits(), q, q));
            self.trap_if(b_cond(NE), overflow, pos);
            if !div {
                self.push(msub(false, d, X16, m, n));
            }
            return;
        }
        if may_overflow {
            // n - 1 overflows only for MIN.
            if divisor.is_none() {
                self.push(adds_imm(x, ZR, m, 1));
                self.push(ccmp_imm(x, n, 1, EQ));
            } else {
                self.push(subs_imm(x, ZR, n, 1));
            }
            self.trap_if(b_cond(VS), overflow, pos);
        }
        let d = self.dst(f, i, !x);
        let divide = if signed { sdiv } else { udiv };
        if div {
            self.push(divide(x, d, n, m));
        } else {
            self.push(divide(x, X16, n, m));
            self.push(msub(x, d, X16, m, n));
        }
    }

    fn cmp(&mut self, i: u32, op: CmpOp, ty: Ty, a: Value, b: Value) {
        let x = ty.bits() == 64;
        let (mut a, mut b) = (self.root(a), self.root(b));
        let signed = ty.is_signed();
        let float = ty.is_float();
        let mut op = op;
        if let (Some(p), Some(q)) = (self.constant(a), self.constant(b)) {
            self.release(a);
            self.release(b);
            let order = if ty == Ty::F64 {
                f64::from_bits(p).partial_cmp(&f64::from_bits(q))
            } else if ty == Ty::F32 {
                f32::from_bits(p as u32).partial_cmp(&f32::from_bits(q as u32))
            } else if signed {
                Some((extend(ty, p) as i64).cmp(&(extend(ty, q) as i64)))
            } else {
                Some(p.cmp(&q))
            };
            let holds = match op {
                CmpOp::Eq => order.is_some_and(|o| o.is_eq()),
                CmpOp::Ne => order.is_none_or(|o| o.is_ne()),
                CmpOp::Lt => order.is_some_and(|o| o.is_lt()),
                CmpOp::Le => order.is_some_and(|o| o.is_le()),
                CmpOp::Gt => order.is_some_and(|o| o.is_gt()),
                CmpOp::Ge => order.is_some_and(|o| o.is_ge()),
            };
            self.define(i, Kind::Const, holds as u64);
            return;
        }
        if self.vals[i as usize].uses == 0 {
            self.release(a);
            self.release(b);
            return;
        }
        if self.constant(a).is_some() {
            std::mem::swap(&mut a, &mut b);
            op = match op {
                CmpOp::Eq => CmpOp::Eq,
                CmpOp::Ne => CmpOp::Ne,
                CmpOp::Lt => CmpOp::Gt,
                CmpOp::Le => CmpOp::Ge,
                CmpOp::Gt => CmpOp::Lt,
                CmpOp::Ge => CmpOp::Le,
            };
        }
        let constant = self.constant(b);
        if constant == Some(0)
            && !float
            && matches!(op, CmpOp::Eq | CmpOp::Ne)
            && self.branched_on == i
            && i + 1 == self.end
            && self.vals[i as usize].uses == 1
        {
            self.release(b);
            self.define(i, Kind::IsZero, a as u64);
            let x_flag = if x { F_64 } else { 0 };
            self.vals[i as usize].flags |= x_flag | if op == CmpOp::Ne { F_NONZERO } else { 0 };
            return;
        }
        self.save_flags();
        if float {
            let single = ty == Ty::F32;
            if constant.is_some_and(|c| c & !(1u64 << (ty.bits() - 1)) == 0) {
                self.release(b);
                let n = self.reg(a);
                self.push(fp_s(fcmp_zero(n - D0), single));
            } else {
                let n = self.reg(a);
                let m = self.reg(b);
                self.push(fp_s(fcmp(n - D0, m - D0), single));
            }
        } else if let Some((imm, flip)) = constant.and_then(|c| signed_imm(c, x)) {
            self.release(b);
            let n = self.reg(a);
            self.push(if flip { adds_imm } else { subs_imm }(x, ZR, n, imm));
        } else {
            let n = self.reg(a);
            let m = self.reg(b);
            self.push(shifted(SUBS, x, ZR, n, m, LSL, 0));
        }
        self.define(i, Kind::Flags, 0);
        self.vals[i as usize].reg = match (op, signed) {
            (CmpOp::Eq, _) => EQ,
            (CmpOp::Ne, _) => NE,
            // These are false with a NaN.
            (CmpOp::Lt, _) if float => MI,
            (CmpOp::Le, _) if float => LS,
            (CmpOp::Gt, _) if float => GT,
            (CmpOp::Ge, _) if float => GE,
            (CmpOp::Lt, true) => LT,
            (CmpOp::Le, true) => LE,
            (CmpOp::Gt, true) => GT,
            (CmpOp::Ge, true) => GE,
            (CmpOp::Lt, false) => LO,
            (CmpOp::Le, false) => LS,
            (CmpOp::Gt, false) => HI,
            (CmpOp::Ge, false) => HS,
        } as u8;
        self.flags = i;
    }

    fn not(&mut self, f: &IrFn, i: u32, ty: Ty, a: Value) {
        let a = self.root(a);
        let x = ty.bits() == 64;
        if let Some(c) = self.constant(a) {
            self.release(a);
            self.define(i, Kind::Const, canon(ty, !c));
        } else if self.vals[i as usize].uses == 0 {
            self.release(a);
        } else if ty == Ty::Bool && self.vals[a as usize].kind == Kind::Flags && self.vals[a as usize].rem == 1 {
            self.release(a);
            self.define(i, Kind::Flags, 0);
            self.vals[i as usize].reg = self.vals[a as usize].reg ^ 1;
            self.flags = i;
        } else {
            let n = self.reg(a);
            let d = self.dst(f, i, !x);
            self.push(if ty.bits() < 32 && !ty.is_signed() {
                logic_imm(EOR, false, d, n, bitmask(canon(ty, !0), false).unwrap())
            } else {
                shifted(ORN, x, d, ZR, n, LSL, 0)
            });
        }
    }

    fn neg(&mut self, f: &IrFn, i: u32, ty: Ty, a: Value, trap: bool, pos: Pos) {
        let a = self.root(a);
        let x = ty.bits() == 64;
        if let Some(c) = self.constant(a) {
            self.release(a);
            if ty == Ty::F64 {
                self.define(i, Kind::Const, c ^ 1 << 63);
            } else if ty == Ty::F32 {
                self.define(i, Kind::Const, c ^ 1 << 31);
            } else if trap && c == canon(ty, 1 << (ty.bits() - 1)) {
                self.trap_always(i, T_NEG, pos);
            } else {
                self.define(i, Kind::Const, canon(ty, c.wrapping_neg()));
            }
            return;
        }
        if ty.is_float() {
            let n = self.reg(a);
            let d = self.dst(f, i, false);
            self.push(fp_s(fp2(FNEG, d - D0, n - D0), ty == Ty::F32));
            return;
        }
        if trap {
            self.save_flags();
        }
        let n = self.reg(a);
        let d = self.dst(f, i, !x);
        if ty.bits() < 32 {
            self.push(shifted(SUB, false, d, ZR, n, LSL, 0));
            self.narrow(i, ty, trap, T_NEG, pos);
            return;
        }
        self.push(shifted(if trap { SUBS } else { SUB }, x, d, ZR, n, LSL, 0));
        if trap {
            self.trap_if(b_cond(VS), T_NEG, pos);
        }
    }

    fn cast(&mut self, f: &IrFn, i: u32, from: Ty, to: Ty, a: Value) {
        let a = self.root(a);
        if let Some(c) = self.constant(a) {
            self.release(a);
            self.define(i, Kind::Const, cast_const(from, to, c));
            return;
        }
        if self.vals[i as usize].uses == 0 {
            self.release(a);
            return;
        }
        if from.is_float() || to.is_float() {
            if from == to {
                self.alias(i, a);
                self.release(a);
                return;
            }
            let n = self.reg(a);
            let d = self.dst(f, i, !to.is_float() && to.bits() < 64);
            if from.is_float() && to.is_float() {
                self.push(if to == Ty::F64 { fcvt_d_s(d - D0, n - D0) } else { fcvt_s_d(d - D0, n - D0) });
            } else if to.is_float() {
                self.push(fp_s(cvt_to_f(from.is_signed(), from.bits() == 64, d - D0, n), to == Ty::F32));
            } else {
                self.float_to_int(from == Ty::F32, to, d, n - D0);
            }
            return;
        }
        let clean = self.vals[a as usize].flags & F_CLEAN != 0;
        if to.bits() == 64 && from.bits() < 64 && from.is_signed() {
            let n = self.reg(a);
            let d = self.dst(f, i, false);
            self.push(sxtw(d, n));
        } else if to == Ty::U32 && !is_clean(from) && !clean {
            let n = self.reg(a);
            let d = self.dst(f, i, true);
            self.push(mov_w(d, n));
        } else if to.bits() < 32 && !holds_all(to, from) {
            let n = self.reg(a);
            let d = self.dst(f, i, true);
            self.push(ext(to.is_signed(), to.bits(), d, n));
        } else {
            self.alias(i, a);
            self.release(a);
        }
    }

    // ------------------------------------------------------------ F64

    /// `n` is the number of a float register (`s` if `single`, else `d`).
    fn float_to_int(&mut self, single: bool, to: Ty, d: u32, n: u32) {
        let (signed, bits) = (to.is_signed(), to.bits());
        if bits >= 32 {
            self.push(fp_s(cvt_from_f(signed, bits == 64, d, n, 0), single));
            return;
        }
        // Move the limits of the type to those of a 32-bit register, where the
        // conversion saturates. Shifting back rounds down, so a number that may
        // be negative has to be whole before.
        let mut n = n;
        if signed {
            self.push(fp_s(fp2(FRINTZ, D30 - D0, n), single));
            n = D30 - D0;
        }
        let by = 32 - bits;
        self.push(fp_s(cvt_from_f(signed, false, d, n, by), single));
        self.push(shift_imm(if signed { ASR } else { LSR }, false, d, d, by));
    }

    fn float_bin(&mut self, f: &IrFn, i: u32, op: BinOp, ty: Ty, a: u32, b: u32) {
        let single = ty == Ty::F32;
        if let (Some(p), Some(q)) = (self.constant(a), self.constant(b)) {
            self.release(a);
            self.release(b);
            let bits = if single {
                let (p, q) = (f32::from_bits(p as u32), f32::from_bits(q as u32));
                match op {
                    BinOp::Add => p + q,
                    BinOp::Sub => p - q,
                    BinOp::Mul => p * q,
                    BinOp::Div => p / q,
                    BinOp::Rem => p % q,
                    _ => unreachable!("{op:?} of F32"),
                }.to_bits() as u64
            } else {
                let (p, q) = (f64::from_bits(p), f64::from_bits(q));
                match op {
                    BinOp::Add => p + q,
                    BinOp::Sub => p - q,
                    BinOp::Mul => p * q,
                    BinOp::Div => p / q,
                    BinOp::Rem => p % q,
                    _ => unreachable!("{op:?} of F64"),
                }.to_bits()
            };
            self.define(i, Kind::Const, bits);
        } else if self.vals[i as usize].uses == 0 {
            self.release(a);
            self.release(b);
        } else if op == BinOp::Rem {
            if single {
                self.save_flags();
                self.arguments(0, &[Value(a), Value(b)]);
                self.push(fcvt_d_s(0, 0));
                self.push(fcvt_d_s(1, 1));
                self.branch_link(Target::Import(Import::Fmod));
                self.push(fcvt_s_d(0, 0));
                self.returned(i, Ty::F32);
            } else {
                self.call(i, Target::Import(Import::Fmod), &[Value(a), Value(b)], Ty::F64);
            }
        } else {
            let opcode = match op {
                BinOp::Add => FADD,
                BinOp::Sub => FSUB,
                BinOp::Mul => FMUL,
                BinOp::Div => FDIV,
                _ => unreachable!("{op:?} of float"),
            };
            let n = self.reg(a);
            let m = self.reg(b);
            let d = self.dst(f, i, false);
            self.push(fp_s(fp3(opcode, d - D0, n - D0, m - D0), single));
        }
    }

    fn float_op(&mut self, f: &IrFn, i: u32, op: FloatOp, ty: Ty, a: Value) {
        let single = ty == Ty::F32;
        let a = self.root(a);
        if let Some(c) = self.constant(a) {
            self.release(a);
            let bits = if single {
                let x = f32::from_bits(c as u32);
                match op {
                    FloatOp::Sqrt => x.sqrt(),
                    FloatOp::Abs => x.abs(),
                    FloatOp::Floor => x.floor(),
                    FloatOp::Ceil => x.ceil(),
                    FloatOp::Trunc => x.trunc(),
                    FloatOp::Round => x.round(),
                }.to_bits() as u64
            } else {
                let x = f64::from_bits(c);
                match op {
                    FloatOp::Sqrt => x.sqrt(),
                    FloatOp::Abs => x.abs(),
                    FloatOp::Floor => x.floor(),
                    FloatOp::Ceil => x.ceil(),
                    FloatOp::Trunc => x.trunc(),
                    FloatOp::Round => x.round(),
                }.to_bits()
            };
            self.define(i, Kind::Const, bits);
            return;
        }
        let opcode = match op {
            FloatOp::Sqrt => FSQRT,
            FloatOp::Abs => FABS,
            FloatOp::Floor => FRINTM,
            FloatOp::Ceil => FRINTP,
            FloatOp::Trunc => FRINTZ,
            FloatOp::Round => FRINTA,
        };
        let n = self.reg(a);
        let d = self.dst(f, i, false);
        self.push(fp_s(fp2(opcode, d - D0, n - D0), single));
    }

    fn fma_op(&mut self, f: &IrFn, i: u32, ty: Ty, a: Value, b: Value, c: Value) {
        let single = ty == Ty::F32;
        let (a, b, c) = (self.root(a), self.root(b), self.root(c));
        if let (Some(p), Some(q), Some(r)) = (self.constant(a), self.constant(b), self.constant(c)) {
            self.release(a);
            self.release(b);
            self.release(c);
            let bits = if single {
                f32::from_bits(p as u32).mul_add(f32::from_bits(q as u32), f32::from_bits(r as u32)).to_bits() as u64
            } else {
                f64::from_bits(p).mul_add(f64::from_bits(q), f64::from_bits(r)).to_bits()
            };
            self.define(i, Kind::Const, bits);
            return;
        }
        if self.vals[i as usize].uses == 0 {
            self.release(a);
            self.release(b);
            self.release(c);
            return;
        }
        let mut scratch = D31;
        let mut load = |s: &mut Self, root: u32| -> u32 {
            if s.vals[root as usize].kind == Kind::Const {
                let data = s.vals[root as usize].data;
                s.release(root);
                let r = scratch;
                s.load_const(r, data);
                scratch = D30;
                r
            } else {
                s.reg(root)
            }
        };
        let n = load(self, a);
        let m = load(self, b);
        let acc = load(self, c);
        let d = self.dst(f, i, false);
        self.push(fp_s(fmadd(d - D0, n - D0, m - D0, acc - D0), single));
    }

    fn bit_op(&mut self, f: &IrFn, i: u32, op: BitOp, ty: Ty, a: Value) {
        let a = self.root(a);
        let bits = ty.bits();
        let ret = match op {
            BitOp::LeadingZeros | BitOp::TrailingZeros | BitOp::CountOnes => Ty::U32,
            BitOp::SwapBytes | BitOp::ReverseBits => ty,
        };
        if let Some(c) = self.constant(a) {
            self.release(a);
            let x = c & (!0u64 >> (64 - bits));
            let v = match op {
                BitOp::LeadingZeros => (x.leading_zeros() - (64 - bits)) as u64,
                BitOp::TrailingZeros => if x == 0 { bits as u64 } else { x.trailing_zeros() as u64 },
                BitOp::CountOnes => x.count_ones() as u64,
                BitOp::SwapBytes => match bits {
                    8 => x,
                    16 => (x as u16).swap_bytes() as u64,
                    32 => (x as u32).swap_bytes() as u64,
                    _ => x.swap_bytes(),
                },
                BitOp::ReverseBits => x.reverse_bits() >> (64 - bits),
            };
            self.define(i, Kind::Const, canon(ret, v));
            return;
        }
        if self.vals[i as usize].uses == 0 {
            self.release(a);
            return;
        }
        let x = bits == 64;
        let n = self.reg(a);
        let d = self.dst(f, i, ret.bits() < 64);
        match op {
            BitOp::LeadingZeros => {
                if bits >= 32 {
                    self.push(clz(x, d, n));
                } else {
                    self.push(clz(false, d, n));
                    self.push(sub_imm(false, d, d, 32 - bits));
                }
            }
            BitOp::TrailingZeros => {
                if bits >= 32 {
                    self.push(rbit(x, X16, n));
                    self.push(clz(x, d, X16));
                } else {
                    self.push(logic_imm(ORR, false, X16, n, bitmask(1 << bits, false).unwrap()));
                    self.push(rbit(false, X16, X16));
                    self.push(clz(false, d, X16));
                }
            }
            BitOp::CountOnes => {
                let v = D30 - D0;
                self.push(if x { fmov_dx(v, n) } else { fmov_sw(v, n) });
                self.push(cnt_8b(v, v));
                if bits != 8 {
                    self.push(addv_8b(v, v));
                }
                self.push(fmov_ws(d, v));
            }
            BitOp::SwapBytes => match bits {
                8 => if d != n { self.push(mov_w(d, n)); },
                16 => {
                    self.push(rev16(false, d, n));
                    self.push(ext(false, 16, d, d));
                }
                _ => self.push(rev(x, d, n)),
            },
            BitOp::ReverseBits => {
                if bits >= 32 {
                    self.push(rbit(x, d, n));
                } else {
                    self.push(rbit(false, X16, n));
                    self.push(shift_imm(LSR, false, d, X16, 32 - bits));
                }
            }
        }
    }

    fn rotate_op(&mut self, f: &IrFn, i: u32, left: bool, ty: Ty, a: Value, b: Value) {
        let (a, b) = (self.root(a), self.root(b));
        let bits = ty.bits();
        let x = bits == 64;
        if let (Some(ca), Some(cb)) = (self.constant(a), self.constant(b)) {
            self.release(a);
            self.release(b);
            let ax = ca & (!0u64 >> (64 - bits));
            let n = (cb as u32) & (bits - 1);
            let v = if n == 0 { ax } else if left { (ax << n) | (ax >> (bits - n)) } else { (ax >> n) | (ax << (bits - n)) };
            self.define(i, Kind::Const, canon(ty, v));
            return;
        }
        if self.vals[i as usize].uses == 0 {
            self.discard(a);
            self.discard(b);
            return;
        }
        if let Some(cb) = self.constant(b) {
            self.release(b);
            let k = (cb as u32) & (bits - 1);
            let r = if left { (bits - k) & (bits - 1) } else { k };
            let n = self.reg(a);
            let d = self.dst(f, i, !x);
            if r == 0 {
                if d != n {
                    self.push(if x { mov(d, n) } else { mov_w(d, n) });
                }
            } else if bits >= 32 {
                self.push(ror_imm(x, d, n, r));
            } else {
                self.push(shifted(ORR, false, X16, n, n, LSL, bits));
                self.push(shift_imm(LSR, false, d, X16, r));
                self.push(ext(false, bits, d, d));
            }
            return;
        }
        let n = self.reg(a);
        let m = self.reg(b);
        let d = self.dst(f, i, !x);
        if bits >= 32 {
            let amt = if left {
                self.push(shifted(SUB, false, X16, ZR, m, LSL, 0));
                X16
            } else {
                m
            };
            self.push(shift_reg(ROR, x, d, n, amt));
        } else {
            self.push(shifted(ORR, false, X16, n, n, LSL, bits));
            let amt = if left {
                self.push(shifted(SUB, false, X17, ZR, m, LSL, 0));
                X17
            } else {
                m
            };
            self.push(logic_imm(AND, false, X17, amt, bitmask((bits - 1) as u64, false).unwrap()));
            self.push(shift_reg(LSR, false, d, X16, X17));
            self.push(ext(false, bits, d, d));
        }
    }

    fn mul_hi_op(&mut self, f: &IrFn, i: u32, ty: Ty, a: Value, b: Value) {
        let (a, b) = (self.root(a), self.root(b));
        let x = ty.bits() == 64;
        if let (Some(ca), Some(cb)) = (self.constant(a), self.constant(b)) {
            self.release(a);
            self.release(b);
            let hi = if ty.is_signed() {
                let (xa, xb) = (extend(ty, ca) as i64 as i128, extend(ty, cb) as i64 as i128);
                ((xa * xb) >> ty.bits()) as u64
            } else {
                ((ca as u128 * cb as u128) >> ty.bits()) as u64
            };
            self.define(i, Kind::Const, canon(ty, hi));
            return;
        }
        if self.vals[i as usize].uses == 0 {
            self.discard(a);
            self.discard(b);
            return;
        }
        let n = self.reg(a);
        let m = self.reg(b);
        let d = self.dst(f, i, !x);
        if x {
            self.push(if ty.is_signed() { smulh } else { umulh }(d, n, m));
        } else {
            self.push(if ty.is_signed() { smull } else { umull }(d, n, m));
            self.push(shift_imm(LSR, true, d, d, 32));
        }
    }

    // ------------------------------------------------------------ Memory

    /// Tries to make the 64-bit sum `i` an address that needs no code of its
    /// own, or only a part of the load or store that uses it.
    fn address(&mut self, i: u32, a: u32, b: u32) -> bool {
        let (mut a, mut b) = (a, b);
        let mut y = self.vals[b as usize];
        if let (Kind::Slot, Some(c)) = (self.vals[a as usize].kind, self.constant(b)) {
            // Any number of uses, like the address of the slot itself.
            let at = self.vals[a as usize].data.wrapping_add(c);
            self.release(a);
            self.release(b);
            self.define(i, Kind::Slot, at);
            return true;
        }
        let x = self.vals[i as usize];
        if x.uses != 1 || x.flags & F_ADDRESS == 0 || self.constant(a).is_some() {
            return false;
        }
        if y.kind == Kind::Slot {
            // Better as the base, because its offset can be folded there.
            std::mem::swap(&mut a, &mut b);
            y = self.vals[b as usize];
        }
        let (index, by, off) = match y.kind {
            Kind::Const => {
                let Ok(off) = i32::try_from(y.data as i64) else { return false };
                self.release(b);
                (NONE, 0, off)
            }
            Kind::Shift => {
                let (by, kind) = ((y.data >> 32) as u32 & 63, (y.data >> 40) as u32);
                if kind != LSL || by > 4 {
                    return false;
                }
                self.release(b);
                (y.data as u32, by, 0)
            }
            Kind::Mul => return false,
            _ => (b, 0, 0),
        };
        self.define(i, Kind::Addr, a as u64 | (index as u64) << 32);
        self.vals[i as usize].reg = by as u8;
        self.vals[i as usize].home = off as u32;
        true
    }

    /// Consumes one use of an address and returns where it points, `off` bytes
    /// further on. The registers are valid like those from `reg`.
    fn place(&mut self, addr: Value, off: i32) -> Place {
        let addr = self.root(addr);
        let mut p = Place { base: SP, index: None, off: off as i64 };
        let mut base = addr;
        let x = self.vals[addr as usize];
        if x.kind == Kind::Addr {
            self.release(addr);
            p.off = p.off.wrapping_add(x.home as i32 as i64);
            let index = (x.data >> 32) as u32;
            if index != NONE {
                p.index = Some((self.reg(index), x.reg as u32));
            }
            base = x.data as u32;
        }
        let x = self.vals[base as usize];
        if x.kind == Kind::Slot {
            self.release(base);
            // Addresses are numbers that wrap; only the sum has to make sense.
            p.off = p.off.wrapping_add(x.data as i64);
        } else {
            p.base = self.reg(base);
        }
        p
    }

    /// Emits a load or store of `t`, a register number within its kind.
    /// May overwrite x16.
    fn at_place(&mut self, m: Mem, t: u32, p: Place) {
        let Place { base, index, off } = p;
        let simple = mem_imm(m, t, X16, off).is_some();
        match index {
            None if simple => self.push(mem_imm(m, t, base, off).unwrap()),
            None => {
                let low = off & 0xFFF;
                match mem_imm(m, t, X16, low) {
                    Some(word) if (0..1 << 24).contains(&off) => {
                        self.push(add_imm(true, X16, base, (off >> 12) as u32 | 1 << 12));
                        self.push(word);
                    }
                    _ => {
                        mov_imm(&mut self.code, X16, off as u64);
                        self.push(mem_reg(m, t, base, X16, false));
                    }
                }
            }
            Some((r, by)) if off == 0 && (by == 0 || by == m.log2) => self.push(mem_reg(m, t, base, r, by != 0)),
            Some((r, by)) if simple => {
                self.push(add_ext(X16, base, r, by));
                self.push(mem_imm(m, t, X16, off).unwrap());
            }
            Some((r, by)) => {
                mov_imm(&mut self.code, X16, off as u64);
                self.push(shifted(ADD, true, X16, X16, r, LSL, by));
                self.push(mem_reg(m, t, base, X16, false));
            }
        }
    }

    fn load_from(&mut self, f: &IrFn, i: u32, ty: Ty, addr: Value, off: i32) {
        if self.vals[i as usize].uses == 0 {
            let addr = self.root(addr);
            self.discard(addr);
            return;
        }
        let p = self.place(addr, off);
        let d = self.dst(f, i, ty.bits() < 64);
        let log2 = ty.size().trailing_zeros();
        if d >= D0 {
            self.at_place(Mem::float(log2, true), d - D0, p);
        } else {
            self.at_place(Mem::int(log2, ty.is_signed(), true), d, p);
        }
    }

    fn store_to(&mut self, ty: Ty, addr: Value, off: i32, a: Value) {
        let p = self.place(addr, off);
        let a = self.root(a);
        let log2 = ty.size().trailing_zeros();
        let r = match self.constant(a) {
            // An F64 as well: its bits need no d register to get there.
            Some(c) => {
                self.release(a);
                if c == 0 {
                    ZR
                } else {
                    mov_imm(&mut self.code, X17, c);
                    X17
                }
            }
            None => self.reg(a),
        };
        if r >= D0 {
            self.at_place(Mem::float(log2, false), r - D0, p);
        } else {
            self.at_place(Mem::int(log2, false, false), r, p);
        }
    }

    fn copy(&mut self, to: Value, from: Value, size: u32) {
        if size > MAX_INLINE_COPY {
            self.save_flags();
            self.arguments(0, &[to, from]);
            mov_imm(&mut self.code, 2, size as u64);
            self.branch_link(Target::Import(Import::C(CFn::Memcpy)));
            return;
        }
        let from = self.place(from, 0);
        let to = self.place(to, 0);
        let (from, a) = self.flat(from, X16);
        let (to, b) = self.flat(to, X17);
        let (d, e) = (D30 - D0, D31 - D0);
        let mut at = 0;
        while size - at >= 32 {
            self.push(ldp_q(d, e, from, (a + at) as i32));
            self.push(stp_q(d, e, to, (b + at) as i32));
            at += 32;
        }
        for log2 in (0..5).rev() {
            if size - at >= 1 << log2 {
                let word = |load, base, off: u32| mem_imm(Mem::float(log2, load), d, base, off as i64).unwrap();
                self.push(word(true, from, a + at));
                self.push(word(false, to, b + at));
                at += 1 << log2;
            }
        }
    }

    /// A base register and an offset that is a multiple of 16 and small enough
    /// for every instruction of a short copy.
    fn flat(&mut self, p: Place, scratch: u32) -> (u32, u32) {
        let Place { base, index, off } = p;
        match index {
            None if off & 15 == 0 && (0..=1008 - MAX_INLINE_COPY as i64).contains(&off) => return (base, off as u32),
            None => self.add_offset(scratch, base, off),
            Some((r, by)) if off == 0 => self.push(add_ext(scratch, base, r, by)),
            Some((r, by)) => {
                mov_imm(&mut self.code, scratch, off as u64);
                self.push(shifted(ADD, true, scratch, scratch, r, LSL, by));
                self.push(add_ext(scratch, base, scratch, 0));
            }
        }
        (scratch, 0)
    }

    fn check_bounds(&mut self, index: Value, len: Value, pos: Pos) {
        let (index, len) = (self.root(index), self.root(len));
        let (i, n) = (self.constant(index), self.constant(len));
        if let (Some(i), Some(n)) = (i, n) {
            self.release(index);
            self.release(len);
            if i >= n {
                self.stubs.push(Stub { at: self.here(), target: 0, trap: FIRST_BOUNDS + self.bounds.len() as u32, pos });
                self.bounds.push((Operand::Const(i), Operand::Const(n)));
                self.push(B);
            }
            return;
        }
        self.save_flags();
        // Compare the constant, if there is one, with the register.
        let (a, b, cond) = if i.is_some() { (len, index, LS) } else { (index, len, HS) };
        let imm = self.constant(b).and_then(|c| signed_imm(c, true));
        let r = self.reg(a);
        let other = match (imm, i.or(n)) {
            (Some((imm, flip)), Some(c)) => {
                self.release(b);
                self.push(if flip { adds_imm } else { subs_imm }(true, ZR, r, imm));
                Operand::Const(c)
            }
            (_, c) => {
                let m = self.reg(b);
                self.push(shifted(SUBS, true, ZR, r, m, LSL, 0));
                c.map_or(Operand::Reg(m), Operand::Const)
            }
        };
        let r = Operand::Reg(r);
        self.trap_if(b_cond(cond), FIRST_BOUNDS + self.bounds.len() as u32, pos);
        self.bounds.push(if i.is_some() { (other, r) } else { (r, other) });
    }

    // ------------------------------------------------------------ Calls

    /// Moves values that are needed after a call out of its way. The old
    /// registers and locked ones keep their contents.
    fn save_live(&mut self) {
        let mut rest = self.occupied & CALLER_SAVED;
        let file = |r: u32| if r >= D0 { D_FILE } else { X_FILE };
        while rest != 0 {
            let r = rest.trailing_zeros();
            rest &= rest - 1;
            let v = self.owner.0[r as usize];
            let spare = self.spare & file(r) & !(self.occupied | self.lock);
            if self.vals[v as usize].home == NONE && spare != 0 {
                let to = spare.trailing_zeros();
                self.copy_reg(to, r);
                self.occupied &= !(1 << r);
                self.own(v, to);
            } else {
                self.spill(v);
            }
        }
    }

    fn call(&mut self, i: u32, target: Target, args: &[Value], ret: Ty) {
        self.save_flags();
        self.arguments(0, args);
        self.called(i, target, ret);
    }

    fn format(&mut self, i: u32, ty: Ty, a: Value, buf: Value, mode: u32) {
        self.save_flags();
        self.arguments(0, &[buf, a]);
        mov_imm(&mut self.code, 2, mode as u64);
        let rt = if ty.is_float() { Runtime::FormatF64 } else { Runtime::FormatInt };
        self.called(i, Target::Runtime(rt), Ty::Usize);
    }

    /// The rest of a call once the arguments are in place.
    fn called(&mut self, i: u32, target: Target, ret: Ty) {
        self.branch_link(target);
        self.returned(i, ret);
    }
    /// The result of a call.
    fn returned(&mut self, i: u32, ret: Ty) {
        self.define_reg(i, result(ret), is_clean(ret));
        let x = self.vals[i as usize];
        if x.rem != 0 && x.flags & (F_CROSSES_CALL | F_FLOAT) == F_CROSSES_CALL && self.spare & !self.occupied != 0 {
            // It has to go there sooner or later, and x0 is wanted for arguments.
            self.lock = 0;
            let to = self.pick(i);
            self.push(mov(to, 0));
            self.occupied &= !1;
            self.own(i, to);
        }
    }

    /// Consumes a use of each argument and puts them where a call wants them,
    /// after moving everything else that is still needed out of caller-saved
    /// registers. `first` is the first x register to use.
    fn arguments(&mut self, first: u32, args: &[Value]) {
        // Registers first, as a parallel move. Destinations are numbered 0-7
        // for x0-x7 and 8-15 for d0-d7. `readers` counts, for each register,
        // the arguments still to be copied out of it.
        let register = |k: u32| if k < 8 { k } else { D0 - 8 + k };
        let mut from = [0u8; 16];
        let mut pending = 0u32;
        let mut others = std::mem::take(&mut self.loads);
        let mut readers = [0u8; 64];
        let mut next = [first, 8];
        for &a in args {
            let a = self.root(a);
            let x = self.vals[a as usize];
            let next = &mut next[(x.flags & F_FLOAT != 0) as usize];
            let k = *next;
            *next += 1;
            match x.kind {
                Kind::Reg => {
                    // `save_live` must not reuse it before it is read.
                    self.lock |= 1 << x.reg;
                    if x.reg as u32 != register(k) {
                        from[k as usize] = x.reg;
                        readers[x.reg as usize] += 1;
                        pending |= 1 << k;
                    }
                }
                Kind::Const | Kind::Slot | Kind::Str | Kind::Table | Kind::Func => others.push((register(k), x.kind, x.data)),
                Kind::Mem => others.push((register(k), Kind::Mem, x.home as u64)),
                _ => unreachable!("folded value used on its own"),
            }
        }
        for &a in args {
            let a = self.root(a);
            self.vals[a as usize].rem -= 1;
            // Slots are given back only after the arguments are loaded.
            if self.vals[a as usize].rem == 0 && self.vals[a as usize].kind == Kind::Reg {
                self.drop_if_done(a);
            }
        }
        self.save_live();
        while pending != 0 {
            let mut rest = pending;
            while rest != 0 {
                let k = rest.trailing_zeros();
                rest &= rest - 1;
                if readers[register(k) as usize] == 0 {
                    self.copy_reg(register(k), from[k as usize] as u32);
                    readers[from[k as usize] as usize] -= 1;
                    pending &= !(1 << k);
                }
            }
            // Only cycles are left if nothing could move; break one with x16 or d30.
            if pending != 0 && (0..16).all(|k| pending >> k & 1 == 0 || readers[register(k) as usize] != 0) {
                let r = register(pending.trailing_zeros());
                let scratch = if r >= D0 { D30 } else { X16 };
                self.copy_reg(scratch, r);
                readers[r as usize] = 0;
                for j in 0..16 {
                    if pending >> j & 1 != 0 && from[j] as u32 == r {
                        from[j] = scratch as u8;
                        readers[scratch as usize] += 1;
                    }
                }
            }
        }
        for (r, kind, data) in others.drain(..) {
            match kind {
                Kind::Const => self.load_const(r, data),
                Kind::Mem => self.load(r, data as u32),
                _ => self.load_address(r, kind, data),
            }
        }
        self.loads = others;
        for (k, &a) in args.iter().enumerate() {
            let a = self.root(a);
            let x = self.vals[a as usize];
            if x.rem == 0 && x.kind == Kind::Mem && !args[..k].iter().any(|&b| self.root(b) == a) {
                self.drop_if_done(a);
            }
        }
    }

    /// Turns a run of print instructions into as few calls as possible: one
    /// printf up to each value that printf cannot print. Returns the index of
    /// the instruction after the run.
    fn prints(&mut self, f: &IrFn, first: u32) -> u32 {
        self.save_flags();
        let mut fmt = std::mem::take(&mut self.fmt);
        fmt.clear();
        let mut count = 0;
        // The `PrintFixed` in this printf: its word, and where the format has it.
        let mut fixed = None;
        let mut i = first;
        while i < self.end {
            self.lock = 0;
            match f.insts[i as usize] {
                Inst::PrintStr(s) => {
                    format_text(&mut fmt, &f.strs[s as usize]);
                }
                Inst::PrintVal { ty, a } => {
                    let a = self.root(a);
                    if let Some(c) = self.constant(a) {
                        self.release(a);
                        format_const(&mut fmt, ty, c);
                    } else if ty.is_float() {
                        self.printf(&mut fmt, &mut count, &mut fixed);
                        let rt = if ty == Ty::F32 { Runtime::PrintF32 } else { Runtime::PrintF64 };
                        self.call(i, Target::Runtime(rt), &[Value(a)], Ty::Unit);
                    } else {
                        if count == MAX_PRINT_ARGS {
                            self.printf(&mut fmt, &mut count, &mut fixed);
                            self.lock = 0;
                        }
                        let mut r = self.reg(a);
                        if ty == Ty::Bool {
                            let no = self.string(b"false");
                            self.load_target(X16, no);
                            let yes = self.string(b"true");
                            self.load_target(X17, yes);
                            self.push(subs_imm(false, ZR, r, 0));
                            self.push(csel(true, X16, X17, X16, NE));
                            r = X16;
                        }
                        self.push(str_x(r, SP, count));
                        count += 1;
                        fmt.extend_from_slice(format_spec(ty).as_bytes());
                    }
                }
                Inst::PrintFixed { a, digits } => {
                    let a = self.root(a);
                    if digits <= 99 && let Some(c) = self.constant(a) {
                        self.release(a);
                        write!(fmt, "{:.*}", digits as usize, f64::from_bits(c)).expect("writing to a Vec cannot fail");
                        i += 1;
                        continue;
                    }
                    if count == MAX_PRINT_ARGS || fixed.is_some() {
                        self.printf(&mut fmt, &mut count, &mut fixed);
                        self.lock = 0;
                    }
                    let r = self.reg(a);
                    self.store(r, count);
                    let start = fmt.len();
                    write!(fmt, "%.{digits}f").expect("writing to a Vec cannot fail");
                    fixed = Some((count, start, fmt.len()));
                    count += 1;
                }
                Inst::PrintBytes { addr, len } => {
                    self.printf(&mut fmt, &mut count, &mut fixed);
                    self.lock = 0;
                    self.arguments(1, &[addr, len]);
                    self.branch_link(Target::Runtime(Runtime::PrintBytes));
                }
                _ => break,
            }
            i += 1;
        }
        self.printf(&mut fmt, &mut count, &mut fixed);
        self.fmt = fmt;
        i
    }

    /// Prints what `prints` has collected, and starts over.
    fn printf(&mut self, fmt: &mut Vec<u8>, count: &mut u32, fixed: &mut Option<(u32, usize, usize)>) {
        let arg_count = *count;
        *count = 0;
        let fixed = fixed.take();
        if fmt.is_empty() {
            return;
        }
        self.save_live();
        if self.linux {
            // AAPCS64 passes variadic args in x1..x7 and d0..d7; overflow goes on [sp].
            let mut xi = 1u32;
            for k in 0..arg_count {
                if fixed.is_some_and(|(w, _, _)| w == k) {
                    self.access(Mem::float(3, true), 0, SP, k);
                } else if xi <= 7 {
                    self.push(ldr_x(xi, SP, k));
                    xi += 1;
                } else {
                    self.push(ldr_x(X16, SP, k));
                    self.push(str_x(X16, SP, 0));
                }
            }
            let text = self.string(fmt);
            self.load_target(0, text);
            if let Some((_, start, end)) = fixed {
                fmt.splice(start..end, *b"NaN");
                self.push(fcmp(0, 0));
                let skip = self.here();
                self.push(b_cond(VS ^ 1));
                let text = self.string(fmt);
                self.load_target(0, text);
                let here = self.here();
                patch(&mut self.code, skip, here);
            }
        } else {
            let text = self.string(fmt);
            self.load_target(0, text);
            if let Some((word, start, end)) = fixed {
                // C writes a NaN in its own way, so print it as a string instead.
                fmt.splice(start..end, *b"%s");
                self.access(Mem::float(3, true), D30 - D0, SP, word);
                self.push(fcmp(D30 - D0, D30 - D0));
                let skip = self.here();
                self.push(b_cond(VS ^ 1));
                let nan = self.string(b"NaN");
                self.load_target(X16, nan);
                self.push(str_x(X16, SP, word));
                let text = self.string(fmt);
                self.load_target(0, text);
                let here = self.here();
                patch(&mut self.code, skip, here);
            }
        }
        self.branch_link(Target::Import(Import::Printf));
        self.push(0x36f8_0040); // tbz w0, #31, .+8
        self.branch_link(Target::Runtime(Runtime::PrintError));
        fmt.clear();
    }

    // ------------------------------------------------------------ Panics, frame, fixups

    /// Loads the location and joins the shared tail; the other registers of
    /// the panic routine are already set.
    fn position(&mut self, pos: Pos) {
        if pos == Pos::CALLER {
            if self.unwinds || !self.calls.is_empty() {
                self.push(ldr_x(12, FP, 1));
                self.push(ldr_x(8, FP, 0));
            } else {
                self.push(mov(12, LR));
                self.push(mov(8, FP));
            }
            self.branch_link(Target::Runtime(Runtime::FindCaller));
        } else {
            mov_imm(&mut self.code, 1, pos.line as u64);
            mov_imm(&mut self.code, 2, pos.col as u64);
        }
    }
    fn panic_at(&mut self, pos: Pos) {
        self.position(pos);
        self.panics.push(self.here());
        self.push(B);
    }

    fn trap_site(&mut self, k: usize, pos: Pos, routine: Runtime) {
        if let Ok(i) = self.trap_pads.binary_search_by_key(&k, |p| p.0) {
            self.position(pos);
            self.load_target(3, Target::FnLine);
            self.branch_link(Target::Runtime(routine));
            self.pads.push((self.here(), self.trap_pads[i].1));
        } else { self.panic_at(pos) }
    }

    fn trap_stubs(&mut self) {
        for k in 0..self.stubs.len() {
            let Stub { trap, pos, .. } = self.stubs[k];
            if trap < FIRST_BOUNDS {
                self.stubs[k].target = self.here();
                mov_imm(&mut self.code, 0, trap as u64);
                self.trap_site(k, pos, Runtime::Panic);
            }
        }
        self.panic_tail(Runtime::Panic);
        if self.bounds.is_empty() {
            return;
        }
        for k in 0..self.stubs.len() {
            let Stub { trap, pos, .. } = self.stubs[k];
            if trap >= FIRST_BOUNDS {
                self.stubs[k].target = self.here();
                let (index, len) = self.bounds[(trap - FIRST_BOUNDS) as usize];
                self.move_pair(index, len);
                self.trap_site(k, pos, Runtime::PanicBounds);
            }
        }
        self.panic_tail(Runtime::PanicBounds);
    }

    /// x0 = index, x4 = len.
    fn move_pair(&mut self, index: Operand, len: Operand) {
        let mut index = index;
        if let Operand::Reg(4) = index {
            self.push(mov(X16, 4));
            index = Operand::Reg(X16);
        }
        for (to, from) in [(4, len), (0, index)] {
            match from {
                Operand::Const(c) => mov_imm(&mut self.code, to, c),
                Operand::Reg(r) if r != to => self.push(mov(to, r)),
                Operand::Reg(_) => {}
            }
        }
    }

    /// The code that everything in `panics` jumps to.
    fn panic_tail(&mut self, routine: Runtime) {
        if self.panics.is_empty() {
            return;
        }
        if self.panics.last() == Some(&(self.here() - 1)) {
            // The last stub can fall through.
            self.panics.pop();
            self.code.pop();
        }
        let tail = self.here();
        self.load_target(3, Target::FnLine);
        self.branch_link(Target::Runtime(routine));
        for k in 0..self.panics.len() {
            let at = self.panics[k];
            // A function big enough for this to fail also fails in `finish`.
            patch(&mut self.code, at, tail);
        }
        self.panics.clear();
    }

    /// Sizes of the area for saved registers and of the rest of the frame.
    /// Final once no more spills can happen.
    fn frame(&self) -> (u32, u32) {
        let (x, d) = self.callee_pairs();
        ((x + d + (self.unwinds || !self.calls.is_empty()) as u32) * 16, (self.slot_count * 8 + 15) & !15)
    }

    /// How many pairs of x and d registers to save.
    fn callee_pairs(&self) -> (u32, u32) {
        let pairs = |file: u64| (self.callee_used & file).count_ones().div_ceil(2);
        (pairs(X_FILE), pairs(D_FILE))
    }

    /// Callee-saved registers to save, in pairs.
    fn save_pairs(&self) -> impl DoubleEndedIterator<Item = (u32, u32)> + use<> {
        let (x, d) = self.callee_pairs();
        let frame_record = (self.unwinds || !self.calls.is_empty()).then_some((FP, LR));
        // An odd count also saves one register that is not used. That needs no
        // extra instruction, and the numbers of both kinds are even, so it
        // always exists.
        let pairs = |first: u32, n: u32| (0..n).map(move |k| (first + 2 * k, first + 2 * k + 1));
        frame_record.into_iter().chain(pairs(FIRST_CALLEE, x)).chain(pairs(D0 + 8, d))
    }

    fn epilogue(&mut self) {
        let (saved, body) = self.frame();
        if saved + body == 0 || self.rets.is_empty() {
            return;
        }
        if self.rets.last() == Some(&(self.here() - 1)) {
            self.rets.pop();
            self.code.pop();
        }
        let start = self.here();
        for k in 0..self.rets.len() {
            let at = self.rets[k];
            self.code[at as usize] = B;
            patch(&mut self.code, at, start);
        }
        self.restore(saved, body);
        self.push(RET);
    }

    fn restore(&mut self, saved: u32, body: u32) {
        move_sp(&mut self.code, body, true);
        for (k, (a, b)) in self.save_pairs().enumerate().skip(1) {
            let at = 16 * k as i32;
            self.push(if a >= D0 { ldp_d(a - D0, b - D0, SP, at) } else { ldp(a, b, SP, at) });
        }
        if let Some((a, b)) = self.save_pairs().next() {
            let by = saved as i32;
            self.push(if a >= D0 { ldp_d_post(a - D0, b - D0, SP, by) } else { ldp_post(a, b, SP, by) });
        }
    }

    fn finish(&mut self) -> Option<CompiledFn> {
        if self.unfit { return None }
        for k in 0..self.fixes.len() {
            let Fix { at, block } = self.fixes[k];
            if !patch(&mut self.code, at, self.blocks[block as usize].label) {
                return None;
            }
        }
        let head = self.prologue();
        for k in 0..self.stubs.len() {
            let Stub { at, mut target, .. } = self.stubs[k];
            if at < self.early {
                // The prologue will come in between.
                target += head.len() as u32;
            }
            if !patch(&mut self.code, at, target) {
                return None;
            }
        }

        let mut unwind = vec![];
        if self.unwinds {
            let pop = self.here();
            for &at in &self.resumes { assert!(patch(&mut self.code, at, pop)) }
            let (saved, body) = self.frame();
            self.restore(saved, body);
            self.relocs.push(Reloc { at: self.here(), kind: RelocKind::Branch26, target: Target::Runtime(Runtime::Unwind) });
            self.push(B);
            let shift = head.len() as u32;
            unwind = Platform::MacArm64.unwind_sites(&self.code, pop);
            for &(pc, pad) in &self.pads {
                let k = unwind.binary_search_by_key(&(pc * 4), |e| e.0).expect("cleanup at a non-call");
                unwind[k].1 = self.blocks[pad as usize].label * 4;
            }
            for (pc, dst) in &mut unwind { *pc += shift * 4; *dst += shift * 4; }
        }
        let early = self.early as usize;
        let mut code = Vec::with_capacity(self.code.len() + head.len());
        code.extend_from_slice(&self.code[..early]);
        code.extend_from_slice(&head);
        code.extend_from_slice(&self.code[early..]);
        // No code before the prologue has relocations.
        let shift = head.len() as u32;
        self.head = head;
        Some(CompiledFn {
            callers: self.callers.iter().map(|c| Caller { at: c.at + 4 * shift, ..*c }).collect(), unwind, frames: vec![],
            code: Code::Arm64(code),
            relocs: self.relocs.iter().map(|r| Reloc { at: r.at + shift, ..*r }).collect(),
            strs: std::mem::take(&mut self.strs),
            tables: vec![],
        })
    }

    fn prologue(&mut self) -> Vec<u32> {
        let (saved, body) = self.frame();
        let mut code = std::mem::take(&mut self.head);
        code.clear();
        for (k, (a, b)) in self.save_pairs().enumerate() {
            let (down, at) = (-(saved as i32), 16 * k as i32);
            code.push(match (k == 0, a >= D0) {
                (true, false) => stp_pre(a, b, SP, down),
                (false, false) => stp(a, b, SP, at),
                (true, true) => stp_d_pre(a - D0, b - D0, SP, down),
                (false, true) => stp_d(a - D0, b - D0, SP, at),
            });
            if a == FP {
                code.push(add_imm(true, FP, SP, 0));
            }
        }
        // Touch every page of a big frame in order, so that running out of
        // stack always hits the guard page. The distance to what was touched
        // before must never reach a page, so frames that leave more than a
        // little untouched count as big, and the first and last word of what a
        // big one adds are touched too. The first one belongs to the caller.
        let probe = if self.linux { 4096 } else { PAGE };
        let small = if self.linux { 1024 } else { SMALL_FRAME };
        let big = body >= small;
        if big && saved == 0 {
            code.push(ldr_x(ZR, SP, 0));
        }
        let pages = body / probe;
        let page = arith_imm(probe as u64).unwrap();
        if pages > 4 {
            mov_imm(&mut code, X16, pages as u64);
            code.extend([
                sub_imm(true, SP, SP, page),
                str_x(ZR, SP, 0),
                subs_imm(true, X16, X16, 1),
                b_cond(NE) | (-3i32 as u32 & 0x7FFFF) << 5,
            ]);
        } else {
            for _ in 0..pages {
                code.extend([sub_imm(true, SP, SP, page), str_x(ZR, SP, 0)]);
            }
        }
        move_sp(&mut code, body % probe, false);
        if big {
            code.push(str_x(ZR, SP, 0));
        }
        code
    }
}

/// Adds to or subtracts from sp.
fn move_sp(code: &mut Vec<u32>, bytes: u32, up: bool) {
    let op = if up { add_imm } else { sub_imm };
    if bytes >= 1 << 24 {
        mov_imm(code, X16, bytes as u64);
        code.push(if up { add_sp } else { sub_sp }(X16));
        return;
    }
    if bytes >> 12 != 0 {
        code.push(op(true, SP, SP, bytes >> 12 | 1 << 12));
    }
    if bytes & 0xFFF != 0 {
        code.push(op(true, SP, SP, bytes & 0xFFF));
    }
}

/// An add/sub immediate for the constant or, with `true`, for its negation.
/// Adding a nonzero c and subtracting -c set the same flags, so either works
/// for overflow checks and comparisons too.
fn signed_imm(c: u64, x: bool) -> Option<(u32, bool)> {
    let negated = c.wrapping_neg() & if x { !0 } else { 0xFFFF_FFFF };
    arith_imm(c).map(|v| (v, false)).or_else(|| arith_imm(negated).map(|v| (v, true)))
}

/// The register that holds a result of type `ty`.
fn result(ty: Ty) -> u32 {
    if ty.is_float() { D0 } else { 0 }
}

/// Whether the upper half of every register holding a `ty` is zero.
fn is_clean(ty: Ty) -> bool {
    matches!(ty, Ty::U32 | Ty::Bool | Ty::U8 | Ty::U16)
}

/// Whether `to`, a type below 32 bits, has every value of the integer or bool `from`.
fn holds_all(to: Ty, from: Ty) -> bool {
    to == from || from.bits() < to.bits() && (to.is_signed() || !from.is_signed())
}

/// A constant of type `ty` as a register holds it, given its low bits: an i8
/// or i16 is extended to 32 bits, and everything above is zero.
fn canon(ty: Ty, c: u64) -> u64 {
    match ty {
        Ty::I8 => c as i8 as u32 as u64,
        Ty::I16 => c as i16 as u32 as u64,
        _ => c & !0 >> (64 - ty.bits()),
    }
}

/// Widens a constant of type `ty` to 64 bits.
fn extend(ty: Ty, c: u64) -> u64 {
    match ty {
        Ty::I8 => c as i8 as u64,
        Ty::I16 => c as i16 as u64,
        Ty::I32 => c as i32 as u64,
        _ => c,
    }
}

fn cast_const(from: Ty, to: Ty, c: u64) -> u64 {
    let x64 = f64::from_bits(c);
    let x32 = f32::from_bits(c as u32);
    match (from, to) {
        (Ty::F64, Ty::F64) | (Ty::F32, Ty::F32) => c,
        (Ty::F32, Ty::F64) => (x32 as f64).to_bits(),
        (Ty::F64, Ty::F32) => (x64 as f32).to_bits() as u64,
        (Ty::F64, Ty::I8) => canon(to, x64 as i8 as u64),
        (Ty::F64, Ty::U8) => x64 as u8 as u64,
        (Ty::F64, Ty::I16) => canon(to, x64 as i16 as u64),
        (Ty::F64, Ty::U16) => x64 as u16 as u64,
        (Ty::F64, Ty::I32) => canon(to, x64 as i32 as u64),
        (Ty::F64, Ty::U32) => x64 as u32 as u64,
        (Ty::F64, Ty::I64) => x64 as i64 as u64,
        (Ty::F64, _) => x64 as u64,
        (Ty::F32, Ty::I8) => canon(to, x32 as i8 as u64),
        (Ty::F32, Ty::U8) => x32 as u8 as u64,
        (Ty::F32, Ty::I16) => canon(to, x32 as i16 as u64),
        (Ty::F32, Ty::U16) => x32 as u16 as u64,
        (Ty::F32, Ty::I32) => canon(to, x32 as i32 as u64),
        (Ty::F32, Ty::U32) => x32 as u32 as u64,
        (Ty::F32, Ty::I64) => x32 as i64 as u64,
        (Ty::F32, _) => x32 as u64,
        (_, Ty::F64) if from.is_signed() => (extend(from, c) as i64 as f64).to_bits(),
        (_, Ty::F64) => (c as f64).to_bits(),
        (_, Ty::F32) if from.is_signed() => (extend(from, c) as i64 as f32).to_bits() as u64,
        (_, Ty::F32) => (c as f32).to_bits() as u64,
        _ => canon(to, extend(from, c)),
    }
}

/// Evaluates an operation on constants. An error is the trap it causes.
fn fold(op: BinOp, ty: Ty, a: u64, b: u64, trap: bool) -> Result<u64, u32> {
    use BinOp::*;
    let bits = ty.bits();
    let wide = |c: u64| if ty.is_signed() { extend(ty, c) as i64 as i128 } else { c as i128 };
    let (p, q) = (wide(a), wide(b));
    let min = if ty.is_signed() { -1i128 << (bits - 1) } else { 0 };
    let checked = |v: i128, number: u32| {
        let r = canon(ty, v as u64);
        if trap && wide(r) != v { Err(number) } else { Ok(r) }
    };
    match op {
        Add => checked(p + q, T_ADD),
        Sub => checked(p - q, T_SUB),
        // 64-bit unsigned factors can exceed i128.
        Mul => match p.checked_mul(q) {
            Some(v) => checked(v, T_MUL),
            None if trap => Err(T_MUL),
            None => Ok(canon(ty, a.wrapping_mul(b))),
        },
        Div if q == 0 => Err(T_DIV_ZERO),
        Rem if q == 0 => Err(T_REM_ZERO),
        Div if ty.is_signed() && p == min && q == -1 => Err(T_DIV),
        Rem if ty.is_signed() && p == min && q == -1 => Err(T_REM),
        Div => Ok(canon(ty, (p / q) as u64)),
        Rem => Ok(canon(ty, (p % q) as u64)),
        And => Ok(a & b),
        Or => Ok(a | b),
        Xor => Ok(a ^ b),
        Shl if trap && b >= bits as u64 => Err(T_SHL),
        Shr if trap && b >= bits as u64 => Err(T_SHR),
        Shl => Ok(canon(ty, a << (b & (bits as u64 - 1)))),
        Shr => Ok(canon(ty, (p >> (b & (bits as u64 - 1))) as u64)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No test program has a frame this big, so check the arithmetic.
    #[test]
    fn stack_pointer_moves() {
        for bytes in [0, 16, 4080, 4096, 16400, (1 << 24) - 16] {
            for up in [false, true] {
                let mut code = vec![];
                move_sp(&mut code, bytes, up);
                let op = if up { 0x9100_03FF } else { 0xD100_03FF };
                let sum: u32 = code
                    .iter()
                    .map(|w| {
                        assert_eq!(w & !(0x1FFF << 10), op);
                        (w >> 10 & 0xFFF) << (12 * (w >> 22 & 1))
                    })
                    .sum();
                assert_eq!(sum, bytes);
            }
        }
        let mut code = vec![];
        move_sp(&mut code, 1 << 24, false);
        assert_eq!(code, [movz(false, X16, 0x100, 1), sub_sp(X16)]);
    }
}
