//! Register allocation: a greedy allocator over live ranges.
//!
//! Time is counted in points, two per instruction: operands are read at the
//! even one and the result is written at the odd one. A virtual register is
//! live on half-open ranges of points. Block parameters and the arguments that
//! flow into them are merged into bundles where their ranges do not overlap,
//! hottest edges first, which makes most moves disappear.
//!
//! Bundles are taken from a queue, largest first, and get a free register,
//! preferably one that saves a move. If there is none, a bundle may evict
//! others of lower spill weight (cost of memory accesses per unit of length).
//! If that fails too it is split, first along loops, then at calls, then into
//! blocks, and the pieces are queued. What still finds no register lives in a
//! stack slot, or is recomputed if it is a constant. x16, x17, d30 and d31 are
//! kept back for operands in memory, so allocation cannot fail.
//!
//! F64 values live in d registers, all others in x registers. The two classes
//! never compete: each has its own map of occupied registers, and inside this
//! module a register is a number below 32 within its class.
//!
//! A value has one definition, so its slot is written at most once per
//! execution of it, at the cheapest place that dominates every use of the slot.
use crate::NONE;
use crate::cfg::Cfg;
use crate::enc::{fmov_imm, mov_len};
use crate::homes::{Home, Homes};
use crate::isel::{Con, FLOAT, Isel, K, TIED};
use tovi_ssa::Func;
use std::collections::BinaryHeap;

/// Where a value is: an x register below 32, `FLOAT` plus a d register, or
/// `SLOT` plus a stack slot.
pub type Loc = u32;
pub const SLOT: Loc = 64;
/// A constant that is recomputed at each use, or in `Move::src` the constant `c`.
pub const REMAT: Loc = NONE - 1;

/// Compile-time register file description shared between ARM64 and x86-64.
/// Monomorphized over `R: RegFile` so ARM64 incurs zero extra branches or loads.
pub trait RegFile {
    const IS_X64: bool;
    const CALLER: [u32; 2];
    const LIGHT: [u32; 2];
    const CALLEE: [u32; 2];
    const ORDER: [&'static [u8]; 2];
    const RANK: [[u8; 32]; 2];
    const PAIR_SAVE: bool;
    fn first_in_order(class: usize, mask: u32) -> u8;
}

pub struct Arm64Regs;

/// Registers that calls overwrite, per class: x0-x15; d0-d7 and d16-d28.
const CALLER: [u32; 2] = [0xFFFF, 0x1FFF_00FF];
/// The same for `Call::is_light`.
const LIGHT: [u32; 2] = [0b11, CALLER[1]];
/// Those they keep: x19-x28; d8-d15.
pub const CALLEE: [u32; 2] = [0x1FF8_0000, 0xFF00];
/// Preference among equally good registers. x8-x15 and d16-d28 are never arguments.
const ORDER: [&[u8]; 2] = [
    &[8, 9, 10, 11, 12, 13, 14, 15, 7, 6, 5, 4, 3, 2, 1, 0, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28],
    &[16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 7, 6, 5, 4, 3, 2, 1, 0, 8, 9, 10, 11, 12, 13, 14, 15],
];
/// Index of each register in `ORDER[class]`.
const RANK: [[u8; 32]; 2] = [
    [15, 14, 13, 12, 11, 10, 9, 8, 0, 1, 2, 3, 4, 5, 6, 7, 31, 31, 31, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 31, 31, 31],
    [20, 19, 18, 17, 16, 15, 14, 13, 21, 22, 23, 24, 25, 26, 27, 28, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 31, 31, 31],
];

impl RegFile for Arm64Regs {
    const IS_X64: bool = false;
    const CALLER: [u32; 2] = CALLER;
    const LIGHT: [u32; 2] = LIGHT;
    const CALLEE: [u32; 2] = CALLEE;
    const ORDER: [&'static [u8]; 2] = ORDER;
    const RANK: [[u8; 32]; 2] = RANK;
    const PAIR_SAVE: bool = true;

    #[inline]
    fn first_in_order(class: usize, mask: u32) -> u8 {
        if class == 0 {
            let m = mask & 0xFF00;
            if m != 0 { return m.trailing_zeros() as u8; }
            let m = mask & 0x00FF;
            if m != 0 { return (31 - m.leading_zeros()) as u8; }
            mask.trailing_zeros() as u8
        } else {
            let m = mask & 0x1FFF_0000;
            if m != 0 { return m.trailing_zeros() as u8; }
            let m = mask & 0x00FF;
            if m != 0 { return (31 - m.leading_zeros()) as u8; }
            mask.trailing_zeros() as u8
        }
    }
}

#[inline]
fn pick_no_hint<R: RegFile>(class: usize, free: u32, used: u32, cost: f32, price: f32) -> Option<(f32, u8)> {
    let c = free & R::CALLER[class];
    if c != 0 { return Some((0.0, R::first_in_order(class, c))); }
    let u = free & used;
    let n = if cost >= price { free & R::CALLEE[class] & !used } else { 0 };
    if u != 0 && (n == 0 || price > 0.01) {
        Some((-0.01, u.trailing_zeros() as u8))
    } else if n != 0 && (u == 0 || price < 0.01) {
        Some((-price, n.trailing_zeros() as u8))
    } else if u != 0 {
        Some((-0.01, (u | n).trailing_zeros() as u8))
    } else {
        None
    }
}

/// Does the contents of a register or slot outlive a call?
pub fn survives_calls(l: Loc) -> bool { survives_calls_for::<Arm64Regs>(l) }
/// Those of `Call::is_light`?
pub fn survives_light_calls(l: Loc) -> bool { survives_light_calls_for::<Arm64Regs>(l) }

#[inline]
pub fn survives_calls_for<R: RegFile>(l: Loc) -> bool {
    l >= SLOT || R::CALLEE[(l / FLOAT) as usize] >> (l % FLOAT) & 1 != 0
}
#[inline]
pub fn survives_light_calls_for<R: RegFile>(l: Loc) -> bool {
    if R::IS_X64 {
        l >= SLOT || R::LIGHT[(l / FLOAT) as usize] >> (l % FLOAT) & 1 == 0
    } else {
        l >= SLOT || (R::LIGHT[(l / FLOAT) as usize] | 7 << 16) >> (l % FLOAT) & 1 == 0
    }
}

/// Roughly how many simple instructions make a constant.
fn con_len<R: RegFile>(c: Con, float: bool) -> f32 {
    if R::IS_X64 {
        return match c {
            Con::Num(0) => 0.5,
            Con::Num(_) if float => 0.85,
            Con::Num(v) => if v <= u32::MAX as u64 || (i32::MIN as i64..=i32::MAX as i64).contains(&(v as i64)) { 0.55 } else { 0.85 },
            Con::Slot(..) | Con::Str(_) | Con::Table(_) | Con::Func(_) => 0.55,
        };
    }
    match c {
        Con::Num(0) if float => 1.0,
        Con::Num(c) if float => if fmov_imm(c).is_some() { 1.0 } else { mov_len(c) as f32 + 2.0 },
        Con::Num(c) => mov_len(c) as f32,
        Con::Slot(..) => 1.0,
        Con::Str(_) | Con::Table(_) | Con::Func(_) => 2.0,
    }
}

const LOAD: f32 = 1.2;
const STORE: f32 = 1.0;
/// Most words of liveness sets, and most (block, live value) pairs. Beyond
/// that, values used in several blocks live on the stack.
const MAX_LIVE_WORDS: usize = 1 << 20;
const MAX_LIVE_PAIRS: usize = 1 << 21;
const MAX_MERGED_RANGES: u32 = 512;
/// Points per entry of `Ra::summary`.
const CHUNK: u32 = 64;

#[derive(Clone, Copy, Debug)]
pub struct Move { pub key: u32, pub src: Loc, pub dst: Loc, pub c: Con }

/// Phases of the moves before an instruction. Moves of one phase are parallel.
pub const AT_START: u32 = 0;
pub const BEFORE: u32 = 1;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Range { pub from: u32, pub to: u32, pub v: u32 }

#[derive(Clone, Copy, Debug)]
struct Access {
    v: u32,
    at: u32,
    to: u32,
    cost: f32,
    /// Only an edge inside of one bundle, which may cost nothing (see `make_bundles`).
    free: bool,
    /// For the argument of such an edge: its number in `edges` and what it would cost.
    edge: u32,
    saved: f32,
}

fn access(v: u32, at: u32, to: u32, cost: f32) -> Access { Access { v, at, to, cost, free: false, edge: NONE, saved: 0.0 } }

/// In `Ra::set_slot`, before the number of slots is known: that of a home.
const HOME: u32 = 1 << 30;
const UNSET: u8 = 0xFF;
const STACK: u8 = 0xFE;

#[derive(Clone, Copy, Debug)]
struct Bundle {
    /// Slice of `Ra::ranges`, sorted and disjoint.
    at: u32,
    len: u32,
    /// Accesses times their frequency, and that divided by the length.
    cost: f32,
    weight: f32,
    size: u32,
    /// The loop this bundle was cut down to.
    ctx: u32,
    /// Bundles split from the same one share a stack slot.
    set: u32,
    /// 1 for F64.
    class: u8,
    reg: u8,
    /// How it may still be split.
    stage: u8,
    crosses: bool,
    /// Registers that calls in between overwrite.
    lost: u32,
    /// Has evicted others to save a move. Once is enough, or two bundles
    /// that each want to be where the other is would never settle.
    wished: bool,
}

#[derive(Clone, Copy)]
struct Hint { next: u32, at: u32, /** Register, or 32 + virtual register. */ to: u32, w: f32 }

#[derive(Clone, Copy)]
struct Piece { v: u32, from: u32, to: u32, loc: Loc }

#[derive(Default)]
pub struct Ra {
    /// Moves before instructions, sorted by `key`: instruction * 2 + phase.
    pub moves: Vec<Move>,
    /// Moves on edges, sorted by `key`: block * 2 + successor.
    pub edge_moves: Vec<Move>,
    pub slots: u32,
    /// Those of them where values of 16 bytes are, each in two that follow each other; the first has the number of the
    /// value's place. The range begins and ends so that all of them can be at multiples of 16 bytes.
    pub wide_slots: (u32, u32),
    /// Places in the memory of the program that hold values without a register, numbered behind the `slots`.
    pub homes: Vec<Home>,
    /// Which of them each value has, as a `Loc`, or NONE. Empty without `homes`.
    home_of: Vec<Loc>,
    seeker: Homes,
    /// Blocks that touch callee-saved registers or the stack.
    pub touched: Vec<bool>,
    pub callee_used: [u32; 2],
    /// Registers that may be allocated; x15 is kept back if slots may be out
    /// of reach of a load.
    pub far_slots: bool,
    /// All values that cross blocks live on the stack.
    pub simple: bool,
    /// For tests: 1 acts as if the function were huge, 2 as if the work limit
    /// were reached at once.
    pub force: u32,

    // Liveness.
    def_block: Vec<u32>,
    /// Defining instruction, or NONE for parameters.
    def_at: Vec<u32>,
    global: Vec<u32>,
    globals: Vec<u32>,
    words: usize,
    live_in: Vec<u64>,
    kill: Vec<u64>,
    ups: Vec<(u32, u32)>,
    open: Vec<u32>,
    lists: Vec<(u32, u32, u32)>,
    head: Vec<u32>,
    found: Vec<Access>,
    acc: Vec<Access>,
    acc_at: Vec<u32>,
    /// Position of each block in the layout, and the block of each instruction.
    place: Vec<u32>,
    block_of: Vec<u32>,
    pub(crate) calls: Vec<u32>,
    /// How many of `calls`, up to and with each one, are not light.
    heavy: Vec<u32>,

    // Bundles.
    ranges: Vec<Range>,
    bundles: Vec<Bundle>,
    parent: Vec<u32>,
    hints: Vec<Hint>,
    hint_head: Vec<u32>,
    /// The bundle of each value that was given a register last.
    last: Vec<u32>,
    heap: BinaryHeap<(u32, u32)>,

    // Occupied registers per point, and per chunk of points. If there are any
    // F64 values, the same for them follows from `points`, a multiple of CHUNK.
    points: u32,
    occ: Vec<u32>,
    summary: Vec<u32>,
    chunk_head: Vec<u32>,
    nodes: Vec<(u32, u32)>,
    stamp: Vec<u32>,
    vstamp: Vec<u32>,
    clock: u32,
    /// Bundles in each register, and which registers have any.
    count: [[u32; 32]; 2],
    busy: [u32; 2],
    budget: u64,
    frame_freq: f32,
    allowed: [u32; 2],

    // Result.
    loc: Vec<Loc>,
    piece_at: Vec<u32>,
    pieces: Vec<Piece>,
    tmp: Vec<(u32, Range)>,
    /// (weight, number, parameter, argument, index in `found` of the argument's access)
    edges: Vec<(f32, u32, u32, u32, u32)>,
    /// Where each of `found` is in `acc`.
    acc_of: Vec<u32>,
    set_slot: Vec<u32>,
}

/// Marks a value with several pieces in `Ra::loc`.
const PIECES: Loc = NONE - 2;

fn reset<T: Clone>(v: &mut Vec<T>, n: usize, x: T) { v.clear(); v.resize(n, x); }

impl Ra {
    /// `frame` is the block that starts with a `K::Frame`, if any.
    pub fn run(&mut self, f: &Func, cfg: &Cfg, is: &Isel, frame: Option<u32>) {
        self.run_for::<Arm64Regs>(f, cfg, is, frame);
    }

    pub fn run_for<R: RegFile>(&mut self, f: &Func, cfg: &Cfg, is: &Isel, frame: Option<u32>) {
        self.liveness(f, cfg, is);
        self.make_ranges::<R>(f, cfg, is);
        self.make_bundles(cfg, is);
        self.allocate::<R>(cfg, is, frame);
        self.assign_slots::<R>(is);
        self.find_pieces(is);
        self.resolve(f, cfg, is, frame);
        self.find_touched::<R>(cfg, is);
    }

    // ------------------------------------------------------------ Liveness

    fn liveness(&mut self, f: &Func, cfg: &Cfg, is: &Isel) {
        let n = is.vregs.len();
        reset(&mut self.def_block, n, NONE);
        reset(&mut self.def_at, n, NONE);
        reset(&mut self.global, n, NONE);
        reset(&mut self.place, cfg.blocks.len(), NONE);
        reset(&mut self.block_of, is.code.len(), 0);
        self.globals.clear();
        self.ups.clear();
        for (i, &b) in cfg.order.iter().enumerate() {
            self.place[b as usize] = i as u32;
            let s = is.spans[b as usize];
            for i in s.start..s.end {
                self.block_of[i as usize] = b;
                let d = is.code[i as usize].d;
                if d != NONE { self.def_block[d as usize] = b; self.def_at[d as usize] = i; }
            }
            self.each_param(f, is, b, |s, p| s.def_block[p as usize] = b);
        }
        for &b in &cfg.order {
            let s = is.spans[b as usize];
            for i in s.start..s.end { each_use(is, i, |v| self.up(v, b)); }
            for k in 0..2 {
                let e = is.edges[b as usize][k];
                for &(_, a) in &is.edge_moves[e.start as usize..e.end as usize] { if a.v != NONE { self.up(a.v, b); } }
            }
        }
        self.words = self.globals.len().div_ceil(64);
        self.simple = self.force == 1 || self.words * cfg.blocks.len() > MAX_LIVE_WORDS;
        if self.simple { return; }
        let w = self.words;
        reset(&mut self.live_in, w * cfg.blocks.len(), 0);
        reset(&mut self.kill, w * cfg.blocks.len(), 0);
        for (g, &v) in self.globals.iter().enumerate() { self.kill[self.def_block[v as usize] as usize * w + g / 64] |= 1 << (g % 64); }
        for &(v, b) in &self.ups { let g = self.global[v as usize] as usize; self.live_in[b as usize * w + g / 64] |= 1 << (g % 64); }
        if w == 0 { return; }
        let mut changed = true;
        if w == 1 {
            while changed {
                changed = false;
                for &b in cfg.rpo.iter().rev() {
                    let bi = b as usize;
                    let cur = self.live_in[bi];
                    let mut out = 0u64;
                    for &s in cfg.succs(b) { out |= self.live_in[s as usize]; }
                    let new = cur | (out & !self.kill[bi]);
                    if new != cur { self.live_in[bi] = new; changed = true; }
                }
            }
        } else {
            while changed {
                changed = false;
                for &b in cfg.rpo.iter().rev() {
                    for &s in cfg.succs(b) {
                        for k in 0..w {
                            let at = b as usize * w + k;
                            let new = self.live_in[at] | self.live_in[s as usize * w + k] & !self.kill[at];
                            changed |= new != self.live_in[at];
                            self.live_in[at] = new;
                        }
                    }
                }
            }
        }
        self.simple = self.live_in.iter().map(|x| x.count_ones() as usize).sum::<usize>() > MAX_LIVE_PAIRS;
    }

    fn up(&mut self, v: u32, b: u32) {
        if self.def_block[v as usize] == b { return; }
        if self.global[v as usize] == NONE { self.global[v as usize] = self.globals.len() as u32; self.globals.push(v); }
        self.ups.push((v, b));
    }

    /// Calls `g` on the used parameters of block `b`.
    fn each_param(&mut self, f: &Func, is: &Isel, b: u32, mut g: impl FnMut(&mut Self, u32)) {
        if let Some(bl) = f.blocks.get(b as usize) {
            for p in &bl.params { let p = is.vreg_of[p.0 as usize]; if p != NONE { g(self, p); } }
        }
    }

    fn live_into(&self, b: u32, mut g: impl FnMut(u32)) {
        for k in 0..self.words {
            let mut bits = self.live_in[b as usize * self.words + k];
            while bits != 0 { g(self.globals[k * 64 + bits.trailing_zeros() as usize]); bits &= bits - 1; }
        }
    }

    // ------------------------------------------------------------ Ranges

    fn make_ranges<R: RegFile>(&mut self, f: &Func, cfg: &Cfg, is: &Isel) {
        let n = is.vregs.len();
        reset(&mut self.open, n, 0);
        reset(&mut self.head, n, NONE);
        reset(&mut self.hint_head, n, NONE);
        self.lists.clear();
        self.hints.clear();
        self.found.clear();
        self.calls.clear();
        self.edges.clear();
        for &b in cfg.order.iter().rev() {
            let s = is.spans[b as usize];
            let (start, end, freq) = (s.start * 2, s.end * 2, cfg.blocks[b as usize].freq);
            if !self.simple && self.words > 0 {
                for &to in cfg.succs(b) {
                    for k in 0..self.words {
                        let mut bits = self.live_in[to as usize * self.words + k];
                        while bits != 0 { self.open[self.globals[k * 64 + bits.trailing_zeros() as usize] as usize] = end; bits &= bits - 1; }
                    }
                }
            }
            for k in 0..2 {
                let e = is.edges[b as usize][k];
                for &(p, a) in &is.edge_moves[e.start as usize..e.end as usize] {
                    if a.v == NONE { continue; }
                    let to = cfg.blocks[b as usize].succ[k];
                    let w = freq.min(cfg.blocks[to as usize].freq);
                    self.edges.push((w, self.edges.len() as u32, p, a.v, self.found.len() as u32));
                    if self.stacked(a.v) { continue; }
                    self.open[a.v as usize] = end;
                    self.found.push(access(a.v, end - 2, end, w * LOAD));
                }
            }
            for i in (s.start..s.end).rev() {
                let m = &is.code[i as usize];
                let is_call = matches!(m.k, K::Call | K::Print);
                if is_call { self.calls.push(i); }
                if m.d != NONE && !self.stacked(m.d) {
                    let at = i * 2 + 1 + is_call as u32;
                    if self.open[m.d as usize] == 0 { self.open[m.d as usize] = i * 2 + 2 + is_call as u32 * 2; }
                    self.close(m.d, at);
                    self.found.push(access(m.d, at, at + 1, freq * STORE));
                    if is_call { self.hint(m.d, at, 0, freq); }
                    if R::IS_X64 && m.fl & TIED != 0 && m.a != NONE {
                        self.hint(m.d, at, 32 + m.a, freq);
                        self.hint(m.a, i * 2, 32 + m.d, freq);
                    }
                }
                match m.k {
                    K::Call => is.calls[m.n as usize].args_for(R::IS_X64, &is.pool, |a, r| {
                        if a.v != NONE {
                            if r != NONE { self.hint(a.v, i * 2, r % FLOAT, freq); }
                            self.read(a.v, i * 2 + 1, i * 2 + 1, freq);
                        }
                    }),
                    K::Print => {
                        let p = &is.prints[m.n as usize];
                        for a in &is.pool[p.at as usize..p.at as usize + p.tys.len()] { self.read(a.v, i * 2 + 1, i * 2 + 1, freq); }
                    }
                    K::Ret if m.n != NONE => {
                        let a = is.pool[m.n as usize];
                        if a.v != NONE { self.hint(a.v, i * 2, 0, freq); self.read(a.v, i * 2 + 1, i * 2 + 2, freq); }
                    }
                    // Needed only if it panics (on ARM64); on x86-64 `Bounds` compares `a` and `b` directly.
                    K::Bounds => {
                        let w = if R::IS_X64 { freq } else { 0.0 };
                        for v in [m.a, m.b] { if v != NONE { self.read(v, i * 2 + 1, i * 2 + 2, w); } }
                    }
                    _ => for v in [m.a, m.b, m.c] { if v != NONE { self.read(v, i * 2 + 1, i * 2 + 2, freq); } }
                }
            }
            self.each_param(f, is, b, |s, p| {
                if s.open[p as usize] == 0 || s.stacked(p) { return; }
                s.close(p, start);
                s.found.push(access(p, start, start + 1, freq * STORE));
            });
            if b == 0 { for &(p, r) in &is.params { if p != NONE && r < SLOT { self.hint(p, 0, r % FLOAT, freq); } } }
            if !self.simple && self.words > 0 {
                for k in 0..self.words {
                    let mut bits = self.live_in[b as usize * self.words + k];
                    while bits != 0 { self.close(self.globals[k * 64 + bits.trailing_zeros() as usize], start); bits &= bits - 1; }
                }
            }
        }
        self.calls.reverse();
        self.heavy.clear();
        let mut count = 0;
        for &c in &self.calls {
            let m = &is.code[c as usize];
            count += !(m.k == K::Call && is.calls[m.n as usize].is_light()) as u32;
            self.heavy.push(count);
        }
        // Accesses by register, in order of position: they were found backwards
        // and each list is filled from its end.
        reset(&mut self.acc_at, n + 1, 0);
        for a in &self.found { self.acc_at[a.v as usize] += 1; }
        let mut sum = 0;
        for x in &mut self.acc_at { sum += *x; *x = sum; }
        reset(&mut self.acc, self.found.len(), access(0, 0, 0, 0.0));
        reset(&mut self.acc_of, self.found.len(), 0);
        for (i, a) in self.found.iter().enumerate() {
            let x = &mut self.acc_at[a.v as usize];
            *x -= 1;
            self.acc[*x as usize] = *a;
            self.acc_of[i] = *x;
        }
        for v in 0..n {
            if is.vregs[v].is_const {
                let len = con_len::<R>(is.vregs[v].con, is.vregs[v].float);
                for a in &mut self.acc[self.acc_at[v] as usize..self.acc_at[v + 1] as usize] {
                    a.cost *= if a.at % 2 == 1 { 0.0 } else { 0.7 * len / LOAD };
                }
            }
        }
    }

    fn stacked(&self, v: u32) -> bool { self.simple && self.global[v as usize] != NONE }

    fn read(&mut self, v: u32, until: u32, to: u32, freq: f32) {
        if self.stacked(v) { return; }
        if self.open[v as usize] == 0 { self.open[v as usize] = until; }
        self.found.push(access(v, until - 1, to, freq * LOAD));
    }

    fn close(&mut self, v: u32, from: u32) {
        let to = std::mem::take(&mut self.open[v as usize]);
        let h = self.head[v as usize];
        if h != NONE && self.lists[h as usize].0 == to { self.lists[h as usize].0 = from; return; }
        self.head[v as usize] = self.lists.len() as u32;
        self.lists.push((from, to, h));
    }

    fn hint(&mut self, v: u32, at: u32, to: u32, w: f32) {
        self.hints.push(Hint { next: self.hint_head[v as usize], at, to, w });
        self.hint_head[v as usize] = self.hints.len() as u32 - 1;
    }

    // ------------------------------------------------------------ Bundles

    fn make_bundles(&mut self, cfg: &Cfg, is: &Isel) {
        self.ranges.clear();
        self.bundles.clear();
        for v in 0..is.vregs.len() as u32 {
            let at = self.ranges.len() as u32;
            let mut h = self.head[v as usize];
            while h != NONE { let (from, to, next) = self.lists[h as usize]; self.ranges.push(Range { from, to, v }); h = next; }
            self.bundles.push(Bundle {
                at, len: self.ranges.len() as u32 - at, cost: 0.0, weight: 0.0, size: 0, ctx: NONE, set: v, class: is.vregs[v as usize].float as u8, reg: UNSET, stage: 0, crosses: false, lost: 0, wished: false,
            });
        }
        if self.edges.is_empty() { return; }
        self.parent.clear();
        self.parent.extend(0..is.vregs.len() as u32);
        let mut edges = std::mem::take(&mut self.edges);
        if edges.len() > 1 {
            edges.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        }
        for &(w, _, p, a, _) in &edges {
            if self.stacked(p) || self.stacked(a) { continue; }
            let (x, y) = (self.find(p), self.find(a));
            if x != y && !self.merge(x, y) {
                let (at_p, at_a) = (self.first_point(p), self.last_point(a));
                self.hint(p, at_p, 32 + a, w);
                self.hint(a, at_a, 32 + p, w);
            }
        }
        // Where a parameter and its argument are in one bundle, the edge between them costs nothing:
        // both are in the same register or in the same slot. Values that only pass through a loop
        // must not look busy, or they push out those that are used in it. (Where they are used too they keep
        // their weight: it speaks for the register of a value that lives long and is worked with rarely.)
        for (e, &(w, _, p, a, found)) in edges.iter().enumerate() {
            if self.stacked(p) || self.stacked(a) || self.find(p) != self.find(a) { continue; }
            let use_ = &mut self.acc[self.acc_of[found as usize] as usize];
            debug_assert!(use_.v == a);
            (use_.saved, use_.edge) = (use_.cost, e as u32);
            use_.cost = 0.0;
            use_.free = true;
            let def = self.acc_at[p as usize] as usize;
            let def = &mut self.acc[def];
            debug_assert!(def.v == p);
            def.cost = (def.cost - w * STORE).max(0.0);
            def.free = def.cost <= w * 1e-3;
        }
        self.edges = edges;
        self.count_loops(cfg);
    }

    /// Counts the edges in a loop again if their bundle is used there: such a value is worth its register.
    fn count_loops(&mut self, cfg: &Cfg) {
        if cfg.loops.is_empty() { return; }
        let mut list: Vec<(u32, u32)> = vec![];
        for e in 0..self.edges.len() {
            let (_, _, p, a, found) = self.edges[e];
            if !self.stacked(p) && !self.stacked(a) && self.acc[self.acc_of[found as usize] as usize].edge == e as u32 { list.push((self.find(p), e as u32)); }
        }
        list.sort_unstable();
        let mut loops: Vec<u32> = vec![];
        for group in list.chunk_by(|a, b| a.0 == b.0) {
            loops.clear();
            for i in self.slice(group[0].0) {
                for k in self.accesses(self.ranges[i]) {
                    let Access { at, free, .. } = self.acc[k];
                    if free { continue; }
                    let mut l = cfg.blocks[self.block_of[(at / 2) as usize] as usize].lp;
                    while l != NONE && !loops.contains(&l) && loops.len() < 64 { loops.push(l); l = cfg.loops[l as usize].parent; }
                }
            }
            for &(_, e) in group {
                let (_, _, p, _, found) = self.edges[e as usize];
                let at = self.acc[self.acc_at[p as usize] as usize].at;
                if loops.contains(&cfg.blocks[self.block_of[(at / 2) as usize] as usize].lp) { self.count_edge(self.acc_of[found as usize] as usize); }
            }
        }
    }

    /// The edge whose argument is access `k` costs what it would if the two were apart.
    fn count_edge(&mut self, k: usize) {
        let (w, _, p, ..) = self.edges[self.acc[k].edge as usize];
        (self.acc[k].cost, self.acc[k].edge) = (self.acc[k].saved, NONE);
        self.acc[self.acc_at[p as usize] as usize].cost += w * STORE;
    }

    fn first_point(&self, v: u32) -> u32 { let h = self.head[v as usize]; if h == NONE { 0 } else { self.lists[h as usize].0 } }
    fn last_point(&self, v: u32) -> u32 {
        // Close enough: the end of the first range.
        let h = self.head[v as usize];
        if h == NONE { 0 } else { self.lists[h as usize].1 - 1 }
    }

    fn find(&mut self, mut v: u32) -> u32 {
        while self.parent[v as usize] != v {
            self.parent[v as usize] = self.parent[self.parent[v as usize] as usize];
            v = self.parent[v as usize];
        }
        v
    }

    fn merge(&mut self, x: u32, y: u32) -> bool {
        let (p, q) = (self.bundles[x as usize], self.bundles[y as usize]);
        if p.len + q.len > MAX_MERGED_RANGES || p.len == 0 || q.len == 0 { return false; }
        let at = self.ranges.len();
        let (mut i, mut j) = (p.at as usize, q.at as usize);
        let (pe, qe) = (i + p.len as usize, j + q.len as usize);
        let mut last = 0;
        while i < pe || j < qe {
            let take = if j == qe || i < pe && self.ranges[i].from < self.ranges[j].from { i += 1; i - 1 } else { j += 1; j - 1 };
            let r = self.ranges[take];
            if r.from < last { self.ranges.truncate(at); return false; }
            last = r.to;
            self.ranges.push(r);
        }
        self.bundles[x as usize].at = at as u32;
        self.bundles[x as usize].len = p.len + q.len;
        self.bundles[y as usize].len = 0;
        self.parent[y as usize] = x;
        true
    }

    fn slice(&self, b: u32) -> std::ops::Range<usize> { let b = &self.bundles[b as usize]; b.at as usize..(b.at + b.len) as usize }

    /// The accesses of `r.v` inside `r`.
    #[inline]
    fn accesses(&self, r: Range) -> std::ops::Range<usize> {
        let (s, e) = (self.acc_at[r.v as usize] as usize, self.acc_at[r.v as usize + 1] as usize);
        let list = &self.acc[s..e];
        if list.is_empty() { return s..s; }
        if list[0].at >= r.from && list[list.len() - 1].at < r.to { return s..e; }
        if list[0].at >= r.to || list[list.len() - 1].at < r.from { return s..s; }
        if list.len() <= 8 {
            let from = list.iter().position(|a| a.at >= r.from).unwrap_or(list.len());
            let to = list.iter().position(|a| a.at >= r.to).unwrap_or(list.len());
            return s + from..s + to.max(from);
        }
        s + list.partition_point(|a| a.at < r.from)..s + list.partition_point(|a| a.at < r.to)
    }

    fn measure<R: RegFile>(&mut self, is: &Isel, b: u32) {
        let (mut cost, mut size, mut crosses, mut light) = (0.0, 0, false, false);
        let mut extra_lost = 0u32;
        // Calls on ARM64 keep only 8 bytes of d8-d15.
        let half = !R::IS_X64 && is.vectors;
        let has_calls = !self.calls.is_empty();
        let has_clobbers = R::IS_X64 && self.bundles[b as usize].class == 0 && !is.clobbers.is_empty();
        for i in self.slice(b) {
            let r = self.ranges[i];
            size += r.to - r.from;
            for a in self.accesses(r) { cost += self.acc[a].cost; }
            if has_calls && (!crosses || half && is.vregs[r.v as usize].wide) {
                let c = self.calls.partition_point(|&c| c * 2 + 1 < r.from);
                if self.calls.get(c).is_some_and(|&c| c * 2 + 1 < r.to) {
                    let end = c + self.calls[c..].partition_point(|&c| c * 2 + 1 < r.to);
                    crosses |= self.heavy[end - 1] != if c == 0 { 0 } else { self.heavy[c - 1] };
                    light = true;
                    if half && is.vregs[r.v as usize].wide { extra_lost |= R::CALLEE[1]; }
                }
            }
            if has_clobbers {
                let mut c = is.clobbers.partition_point(|&(ci, _)| ci * 2 + 1 < r.from);
                while let Some(&(ci, mask)) = is.clobbers.get(c) {
                    if ci * 2 + 1 >= r.to { break; }
                    extra_lost |= mask;
                    c += 1;
                }
            }
        }
        let x = &mut self.bundles[b as usize];
        let class = x.class as usize;
        (x.cost, x.size, x.crosses) = (cost, size, crosses || light && R::LIGHT[class] == R::CALLER[class]);
        x.lost = (if x.crosses { R::CALLER[class] } else if light { R::LIGHT[class] } else { 0 }) | extra_lost;
        x.weight = cost / (size as f32 * 0.5 + 6.0);
    }

    // ------------------------------------------------------------ Allocation

    fn allocate<R: RegFile>(&mut self, cfg: &Cfg, is: &Isel, frame: Option<u32>) {
        self.points = (is.code.len() as u32 * 2 + 2).next_multiple_of(CHUNK);
        let classes = 1 + is.vregs.iter().any(|v| v.float) as usize;
        let points = self.points as usize * classes;
        reset(&mut self.occ, points, 0);
        reset(&mut self.summary, points / CHUNK as usize, 0);
        reset(&mut self.chunk_head, points / CHUNK as usize, NONE);
        reset(&mut self.last, is.vregs.len(), NONE);
        self.nodes.clear();
        self.heap.clear();
        self.stamp.clear();
        reset(&mut self.vstamp, is.vregs.len(), 0);
        self.clock = 0;
        self.count = [[0; 32]; 2];
        self.busy = [0; 2];
        self.budget = if self.force == 2 { 0 } else { 200_000 + is.code.len() as u64 * 400 };
        self.frame_freq = frame.map_or(1.0, |b| cfg.blocks[b as usize].freq);
        let globals = if self.simple { self.globals.len() } else { 0 };
        self.allowed = [R::CALLER[0] | R::CALLEE[0], R::CALLER[1] | R::CALLEE[1]];
        if R::IS_X64 {
            self.far_slots = false;
            if is.expressions { self.allowed[1] &= 0x007F; }
        } else {
            self.far_slots = (is.vregs.len() + globals) * if self.simple && is.vectors { 2 } else { 1 } + 8 > 4000;
            if is.expressions { self.allowed[1] &= 0x007f_ffff; }
            if self.far_slots { self.allowed[0] &= !(1 << 15); }
        }
        for i in 0..self.calls.len() {
            let heavy = self.heavy[i] != if i == 0 { 0 } else { self.heavy[i - 1] };
            for (k, lost) in if heavy { R::CALLER } else { R::LIGHT }.into_iter().enumerate().take(classes) {
                let p = self.calls[i] as usize * 2 + 1 + self.points as usize * k;
                self.occ[p] = lost;
                self.summary[p / CHUNK as usize] |= lost;
            }
        }
        if R::IS_X64 {
            for &(ci, mask) in &is.clobbers {
                let p = ci as usize * 2 + 1;
                self.occ[p] |= mask;
                self.summary[p / CHUNK as usize] |= mask;
            }
        }
        for b in 0..self.bundles.len() as u32 {
            if self.bundles[b as usize].len == 0 { continue; }
            self.bundles[b as usize].set = b;
            self.measure::<R>(is, b);
            if let Some(s) = frame && self.bundles[b as usize].crosses && self.split_at_frame::<R>(cfg, is, b, s) { continue; }
            self.queue(b);
        }
        while let Some((_, b)) = self.heap.pop() { self.place::<R>(cfg, is, !b); }
    }

    fn queue(&mut self, b: u32) {
        let x = &self.bundles[b as usize];
        // Pieces without accesses come last: they only follow their neighbours.
        self.heap.push((if x.cost == 0.0 { 0 } else { x.size }, !b));
    }

    fn new_bundle<R: RegFile>(&mut self, is: &Isel, at: usize, like: u32, ctx: u32, stage: u8) -> u32 {
        let b = self.bundles.len() as u32;
        let Bundle { set, class, .. } = self.bundles[like as usize];
        self.bundles.push(Bundle {
            at: at as u32, len: (self.ranges.len() - at) as u32, cost: 0.0, weight: 0.0, size: 0, ctx, set, class, reg: UNSET, stage, crosses: false, lost: 0, wished: false,
        });
        self.measure::<R>(is, b);
        b
    }

    /// Where the points of the bundle's class start in `occ`.
    fn base(&self, b: u32) -> u32 { self.bundles[b as usize].class as u32 * self.points }
    /// Callee-saved registers in use.
    fn callee<R: RegFile>(&self, class: usize) -> u32 { R::CALLEE[class] & self.busy[class] }

    /// Registers that are taken somewhere in the bundle.
    fn conflicts(&mut self, b: u32) -> u32 {
        let mut mask = self.bundles[b as usize].lost;
        let base = self.base(b);
        for i in self.slice(b) {
            let r = self.ranges[i];
            let (from, to) = ((base + r.from) as usize, (base + r.to) as usize);
            const C: usize = CHUNK as usize;
            if to - from <= 2 * C {
                for x in &self.occ[from..to] { mask |= x; }
            } else {
                let (a, z) = (from.next_multiple_of(C), to / C * C);
                for x in &self.occ[from..a] { mask |= x; }
                for x in &self.summary[a / C..z / C] { mask |= x; }
                for x in &self.occ[z..to] { mask |= x; }
            }
            self.budget = self.budget.saturating_sub(1 + ((to - from) / C) as u64);
        }
        mask
    }

    fn assign(&mut self, b: u32, reg: u8) {
        self.bundles[b as usize].reg = reg;
        let bit = 1 << reg;
        let class = self.bundles[b as usize].class as usize;
        self.count[class][reg as usize] += 1;
        self.busy[class] |= bit;
        let base = self.base(b);
        for i in self.slice(b) {
            let r = Range { from: base + self.ranges[i].from, to: base + self.ranges[i].to, v: self.ranges[i].v };
            for x in &mut self.occ[r.from as usize..r.to as usize] { *x |= bit; }
            for c in r.from / CHUNK..=(r.to - 1) / CHUNK {
                self.summary[c as usize] |= bit;
                let h = self.chunk_head[c as usize];
                if h == NONE || self.nodes[h as usize].0 != b {
                    self.chunk_head[c as usize] = self.nodes.len() as u32;
                    self.nodes.push((b, h));
                }
            }
            self.last[r.v as usize] = b;
        }
    }

    fn evict(&mut self, b: u32) {
        let reg = std::mem::replace(&mut self.bundles[b as usize].reg, UNSET);
        let bit = 1u32 << reg;
        let class = self.bundles[b as usize].class as usize;
        self.count[class][reg as usize] -= 1;
        if self.count[class][reg as usize] == 0 { self.busy[class] &= !bit; }
        let base = self.base(b);
        for i in self.slice(b) {
            let r = Range { from: base + self.ranges[i].from, to: base + self.ranges[i].to, v: self.ranges[i].v };
            for x in &mut self.occ[r.from as usize..r.to as usize] { *x &= !bit; }
            for c in r.from / CHUNK..=(r.to - 1) / CHUNK {
                let at = (c * CHUNK) as usize;
                let end = (at + CHUNK as usize).min(self.occ.len());
                self.summary[c as usize] = self.occ[at..end].iter().fold(0, |a, x| a | x);
            }
        }
        self.queue(b);
    }

    fn overlap(&self, a: u32, b: u32) -> bool {
        let (x, y) = (&self.ranges[self.slice(a)], &self.ranges[self.slice(b)]);
        let (mut i, mut j) = (0, 0);
        if x.len() > 16 { i = x.partition_point(|r| r.to <= y[0].from); }
        if y.len() > 16 { j = y.partition_point(|r| r.to <= x[0].from); }
        while i < x.len() && j < y.len() {
            if x[i].to <= y[j].from { i += 1 } else if y[j].to <= x[i].from { j += 1 } else { return true }
        }
        false
    }

    /// How much each register would save, summed over the bundle's hints.
    fn wishes(&mut self, b: u32) -> ([f32; 32], u32) {
        let mut score = [0f32; 32];
        let mut any = 0u32;
        let x = self.bundles[b as usize];
        let split = x.set != b;
        if !split && x.len == 1 {
            let v = self.ranges[x.at as usize].v;
            let mut h = self.hint_head[v as usize];
            while h != NONE {
                let hint = self.hints[h as usize];
                h = hint.next;
                let reg = if hint.to < 32 { hint.to } else { self.last_reg(hint.to - 32) };
                if reg >= 32 { continue; }
                score[reg as usize] += hint.w;
                any |= 1 << reg;
            }
            return (score, any);
        }
        self.clock += 1;
        for i in self.slice(b) {
            let v = self.ranges[i].v;
            if self.vstamp[v as usize] == self.clock { continue; }
            self.vstamp[v as usize] = self.clock;
            let mut h = self.hint_head[v as usize];
            while h != NONE {
                let x = self.hints[h as usize];
                h = x.next;
                let reg = if x.to < 32 { x.to } else { self.last_reg(x.to - 32) };
                if reg >= 32 || split && !self.covers(b, x.at) { continue; }
                score[reg as usize] += x.w;
                any |= 1 << reg;
            }
            if split && let r @ 0..32 = self.last_reg(v) { score[r as usize] += 0.5 * self.frame_freq; any |= 1 << r; }
        }
        (score, any)
    }

    fn last_reg(&self, v: u32) -> u32 { let b = self.last[v as usize]; if b == NONE { NONE } else { self.bundles[b as usize].reg as u32 } }

    fn covers(&self, b: u32, at: u32) -> bool {
        let s = &self.ranges[self.slice(b)];
        let i = s.partition_point(|r| r.to <= at);
        s.get(i).is_some_and(|r| r.from <= at)
    }

    fn place<R: RegFile>(&mut self, cfg: &Cfg, is: &Isel, b: u32) {
        let x = self.bundles[b as usize];
        if x.len == 0 || x.reg != UNSET { return; }
        let class = x.class as usize;
        let free = self.allowed[class] & !self.conflicts(b);
        let used = self.callee::<R>(class);
        // Registers are saved in pairs on ARM64, individually on x86-64.
        let price = if R::PAIR_SAVE {
            2.0 * self.frame_freq * if used.count_ones() % 2 == 0 { 1.0 } else { 0.6 }
        } else {
            2.0 * self.frame_freq
        };
        let split = x.set != b;
        if !split && x.len == 1 && self.hint_head[self.ranges[x.at as usize].v as usize] == NONE {
            if let Some((_, r)) = pick_no_hint::<R>(class, free, used, x.cost, price) { self.assign(b, r); return; }
            if self.budget != 0 && self.make_room::<R>(b) { return; }
            self.split::<R>(cfg, is, b);
            return;
        }
        let (score, any) = self.wishes(b);
        if x.cost == 0.0 && split {
            // Worth a register only if a neighbouring piece is in it.
            let good = free & any;
            if good == 0 { self.to_stack(b); return; }
        }
        let mut best = pick_no_hint::<R>(class, free & !any, used, x.cost, price);
        let mut m = free & any;
        while m != 0 {
            let r = m.trailing_zeros() as u8;
            m &= m - 1;
            let saved = R::CALLEE[class] >> r & 1 != 0;
            let new = saved && used >> r & 1 == 0;
            if new && x.cost < price { continue; }
            let s = score[r as usize] - if new { price } else if saved { 0.01 } else { 0.0 };
            if best.is_none_or(|(bs, br)| s > bs || (s == bs && R::RANK[class][r as usize] < R::RANK[class][br as usize])) {
                best = Some((s, r));
            }
        }
        // Take a wished-for register from others that have no such wish.
        if any != 0 && self.budget != 0 && !x.wished {
            let have = best.map_or(0.0, |b| b.0.max(0.0));
            let (mut want, mut top) = (32, have);
            let mut m = any;
            while m != 0 {
                let r = m.trailing_zeros() as usize;
                m &= m - 1;
                if score[r] > top { (want, top) = (r, score[r]); }
            }
            if want < 32 && free >> want & 1 == 0 && self.allowed[class] >> want & 1 != 0 && x.lost >> want & 1 == 0
                && best.is_some() && self.take_wish::<R>(b, want as u8, top - have)
            {
                self.bundles[b as usize].wished = true;
                self.assign(b, want as u8);
                return;
            }
        }
        if let Some((_, r)) = best { self.assign(b, r); return; }
        if self.budget != 0 && self.make_room::<R>(b) { return; }
        self.split::<R>(cfg, is, b);
    }

    fn occupants(&mut self, b: u32, mut g: impl FnMut(&Self, u32)) {
        self.clock += 1;
        self.stamp.resize(self.bundles.len(), 0);
        let base = self.base(b);
        for i in self.slice(b) {
            let r = self.ranges[i];
            for c in (base + r.from) / CHUNK..=(base + r.to - 1) / CHUNK {
                let (mut before, mut n) = (NONE, self.chunk_head[c as usize]);
                while n != NONE {
                    let (o, next) = self.nodes[n as usize];
                    self.budget = self.budget.saturating_sub(1);
                    // Those that lost their register leave the list. It gets them again with the next one.
                    if self.bundles[o as usize].reg >= 32 {
                        if before == NONE { self.chunk_head[c as usize] = next } else { self.nodes[before as usize].1 = next }
                        n = next;
                        continue;
                    }
                    (before, n) = (n, next);
                    if self.stamp[o as usize] == self.clock { continue; }
                    self.stamp[o as usize] = self.clock;
                    if self.overlap(b, o) { g(self, o); }
                }
            }
        }
    }

    /// Evicts lighter bundles from one register, if there is one where all are.
    fn make_room<R: RegFile>(&mut self, b: u32) -> bool {
        let x = self.bundles[b as usize];
        let mut heaviest = [0f32; 32];
        let mut total = [0f32; 32];
        self.occupants(b, |s, o| {
            let o = &s.bundles[o as usize];
            heaviest[o.reg as usize] = heaviest[o.reg as usize].max(o.weight);
            total[o.reg as usize] += o.cost;
        });
        let mut best: Option<(f32, f32, u8)> = None;
        let class = x.class as usize;
        for &r in R::ORDER[class] {
            if self.allowed[class] >> r & 1 == 0 || x.lost >> r & 1 != 0 { continue; }
            let i = r as usize;
            if heaviest[i] >= x.weight || total[i] == 0.0 && self.count[class][i] == 0 { continue; }
            if best.is_none_or(|b| (heaviest[i], total[i]) < (b.0, b.1)) { best = Some((heaviest[i], total[i], r)); }
        }
        let Some((_, _, r)) = best else { return false };
        self.clear_register(b, r);
        self.assign(b, r);
        true
    }

    fn clear_register(&mut self, b: u32, r: u8) {
        let mut out = vec![];
        self.occupants(b, |s, o| if s.bundles[o as usize].reg == r { out.push(o) });
        for o in out { self.evict(o); }
    }

    /// Clears `r` for `b` if everything in it can go elsewhere and gains less
    /// than `gain` from being there.
    fn take_wish<R: RegFile>(&mut self, b: u32, r: u8, gain: f32) -> bool {
        let mut out = vec![];
        self.occupants(b, |s, o| if s.bundles[o as usize].reg == r { out.push(o) });
        let mut lost = 0.0;
        let class = self.bundles[b as usize].class as usize;
        let cheap = R::CALLER[class] | self.busy[class];
        for &o in &out {
            lost += self.wishes(o).0[r as usize];
            if lost >= gain * 0.99 || self.allowed[class] & !self.conflicts(o) & cheap == 0 { return false; }
        }
        for o in out { self.evict(o); }
        true
    }

    fn to_stack(&mut self, b: u32) { self.bundles[b as usize].reg = STACK; }

    // ------------------------------------------------------------ Splitting

    fn split<R: RegFile>(&mut self, cfg: &Cfg, is: &Isel, b: u32) {
        if self.budget == 0 { self.to_stack(b); return; }
        loop {
            let x = self.bundles[b as usize];
            self.budget = self.budget.saturating_sub(x.len as u64);
            let done = match x.stage {
                0 => self.split_loops::<R>(cfg, is, b),
                1 => x.crosses && self.split_clusters::<R>(is, b, true),
                2 => self.split_clusters::<R>(is, b, false),
                _ => { self.to_stack(b); return; }
            };
            if done { return; }
            self.bundles[b as usize].stage += 1;
        }
    }

    /// Distributes the ranges of `b` over new bundles according to `tag`, which
    /// maps blocks to a group, and `cut`, a point where the group changes from
    /// the block's to the given one. Returns false if there is only one group.
    fn regroup(&mut self, is: &Isel, b: u32, tag: impl Fn(u32, u32) -> u32, cut: Option<u32>) -> Option<u32> {
        self.tmp.clear();
        for i in self.slice(b) {
            let r = self.ranges[i];
            let mut from = r.from;
            while from < r.to {
                let bl = self.block_of[(from / 2) as usize];
                let mut to = r.to.min(is.spans[bl as usize].end * 2);
                if let Some(c) = cut && from < c && c < to { to = c; }
                let t = tag(bl, from);
                match self.tmp.last_mut() {
                    Some((u, last)) if *u == t && last.v == r.v && last.to == from => last.to = to,
                    _ => self.tmp.push((t, Range { from, to, v: r.v })),
                }
                from = to;
                self.budget = self.budget.saturating_sub(1);
            }
        }
        let first = self.tmp[0].0;
        if self.tmp.iter().all(|t| t.0 == first) { return Some(first); }
        self.tmp.sort_by_key(|t| t.0);
        None
    }

    fn split_loops<R: RegFile>(&mut self, cfg: &Cfg, is: &Isel, b: u32) -> bool {
        loop {
            let ctx = self.bundles[b as usize].ctx;
            match self.regroup(is, b, |bl, _| cfg.child_loop(cfg.blocks[bl as usize].lp, ctx), None) {
                Some(NONE) => return false,
                Some(l) => self.bundles[b as usize].ctx = l,
                None => {
                    self.count_edges(|b| cfg.child_loop(cfg.blocks[b as usize].lp, ctx));
                    self.make_groups::<R>(is, b, |l| if l == NONE { (ctx, 1) } else { (l, 0) });
                    return true;
                }
            }
        }
    }

    /// The groups in `tmp` are about to become bundles. An edge from one to another is no longer free: one
    /// may get a register and the other the slot. Nor are the edges in a group that has work to do: only
    /// what just passes through a loop gives way to everything else.
    fn count_edges(&mut self, tag: impl Fn(u32) -> u32) {
        let tmp = std::mem::take(&mut self.tmp);
        for group in tmp.chunk_by(|a, b| a.0 == b.0) {
            let busy = group.iter().any(|&(_, r)| self.accesses(r).any(|k| !self.acc[k].free));
            for &(_, r) in group {
                for k in self.accesses(r) {
                    let edge = self.acc[k].edge;
                    if edge == NONE { continue; }
                    let at = self.acc[self.acc_at[self.edges[edge as usize].2 as usize] as usize].at;
                    if busy || tag(self.block_of[(at / 2) as usize]) != group[0].0 { self.count_edge(k); }
                }
            }
        }
        self.tmp = tmp;
    }

    fn make_groups<R: RegFile>(&mut self, is: &Isel, b: u32, how: impl Fn(u32) -> (u32, u8)) {
        let tmp = std::mem::take(&mut self.tmp);
        let mut i = 0;
        while i < tmp.len() {
            let (t, at) = (tmp[i].0, self.ranges.len());
            while i < tmp.len() && tmp[i].0 == t { self.ranges.push(tmp[i].1); i += 1; }
            let (ctx, stage) = how(t);
            let n = self.new_bundle::<R>(is, at, b, ctx, stage);
            self.queue(n);
        }
        self.tmp = tmp;
        self.bundles[b as usize].len = 0;
    }

    /// Separates what comes before the prologue, so that a parameter can stay
    /// where it is on a path that returns early.
    fn split_at_frame<R: RegFile>(&mut self, cfg: &Cfg, is: &Isel, b: u32, frame: u32) -> bool {
        let cut = is.spans[frame as usize].start * 2 + 2;
        let one = self.regroup(is, b, |bl, at| (cfg.dominates(frame, bl) && (bl != frame || at >= cut)) as u32, Some(cut));
        if one.is_some() { return false; }
        self.make_groups::<R>(is, b, |_| (NONE, 0));
        true
    }

    /// Cuts out the stretches between calls, or inside blocks, that have more
    /// than one access. The rest goes to the stack.
    fn split_clusters<R: RegFile>(&mut self, is: &Isel, b: u32, by_calls: bool) -> bool {
        // (first point, end) of each stretch.
        let mut keep: Vec<(u32, u32)> = vec![];
        let mut now: Option<(u32, u32, u32, u32)> = None; // (group, from, to, count)
        for i in self.slice(b) {
            let r = self.ranges[i];
            for k in self.accesses(r) {
                let a = self.acc[k];
                if a.free { continue; }
                let group = if by_calls { self.calls.partition_point(|&c| c * 2 + 1 < a.at) as u32 } else { self.block_of[(a.at / 2) as usize] };
                match &mut now {
                    Some((g, _, to, n)) if *g == group => { *to = (*to).max(a.to); *n += 1; }
                    _ => {
                        if let Some((_, from, to, n)) = now && n > 1 { keep.push((from, to)); }
                        now = Some((group, a.at, a.to, 1));
                    }
                }
            }
        }
        if let Some((_, from, to, n)) = now && n > 1 { keep.push((from, to)); }
        let stage = self.bundles[b as usize].stage + 1;
        let ctx = self.bundles[b as usize].ctx;
        let slice = self.slice(b);
        if keep.len() == 1 && keep[0].0 <= self.ranges[slice.start].from && keep[0].1 >= self.ranges[slice.end - 1].to { return false; }
        // Walk ranges and stretches together.
        self.tmp.clear();
        let mut k = 0;
        for i in slice {
            let r = self.ranges[i];
            let mut from = r.from;
            while from < r.to {
                while k < keep.len() && keep[k].1 <= from { k += 1; }
                let (tag, to) = match keep.get(k) {
                    Some(&(s, e)) if s <= from => (k as u32 + 1, e.min(r.to)),
                    Some(&(s, _)) => (0, s.min(r.to)),
                    None => (0, r.to),
                };
                self.tmp.push((tag, Range { from, to, v: r.v }));
                from = to;
            }
        }
        self.tmp.sort_by_key(|t| t.0);
        let rest = self.bundles.len();
        let has_rest = self.tmp.first().is_some_and(|t| t.0 == 0);
        self.make_groups::<R>(is, b, |_| (ctx, stage));
        if has_rest { self.to_stack(rest as u32); }
        true
    }

    // ------------------------------------------------------------ Results

    fn assign_slots<R: RegFile>(&mut self, is: &Isel) {
        self.slots = 0;
        self.wide_slots = (0, 0);
        // (first point, end, set)
        let mut sets: Vec<(u32, u32, u32)> = vec![];
        self.homes.clear();
        self.home_of.clear();
        let seek = R::IS_X64 && !self.simple && is.slot_used.contains(&true);
        // The set of each bundle, if some may have a home
        let mut order: Vec<(u32, u32)> = vec![];
        if seek { self.seeker.clear() }
        for b in 0..self.bundles.len() {
            let x = self.bundles[b];
            if x.len == 0 || x.reg != STACK || is.vregs[self.ranges[x.at as usize].v as usize].is_const { continue; }
            if sets.is_empty() && self.homes.is_empty() { reset(&mut self.set_slot, self.bundles.len(), NONE); }
            if self.set_slot[x.set as usize] != NONE { continue; }
            if seek && let Some(h) = self.find_home(is, x.set, &mut order) {
                let n = self.homes.iter().position(|o| *o == h).unwrap_or(self.homes.len());
                if n == self.homes.len() { self.homes.push(h); }
                self.set_slot[x.set as usize] = HOME + n as u32;
                continue;
            }
            self.set_slot[x.set as usize] = sets.len() as u32;
            sets.push((NONE, 0, x.set));
        }
        if !sets.is_empty() {
            for x in &self.bundles {
                if x.len == 0 || self.set_slot[x.set as usize] >= HOME { continue; }
                let s = &mut sets[self.set_slot[x.set as usize] as usize];
                s.0 = s.0.min(self.ranges[x.at as usize].from);
                s.1 = s.1.max(self.ranges[(x.at + x.len) as usize - 1].to);
            }
            sets.sort_unstable();
            let mut busy: BinaryHeap<std::cmp::Reverse<(u32, u32)>> = BinaryHeap::new();
            let mut wide = vec![];
            if is.vectors {
                let mut of = vec![false; self.bundles.len()];
                for x in &self.bundles { of[x.set as usize] |= x.len != 0 && is.vregs[self.ranges[x.at as usize].v as usize].wide }
                (wide, sets) = sets.into_iter().partition(|s| of[s.2 as usize]);
            }
            for (from, to, set) in sets {
                let slot = match busy.peek() {
                    Some(&std::cmp::Reverse((end, slot))) if end <= from => { busy.pop(); slot }
                    _ => { self.slots += 1; self.slots - 1 }
                };
                self.set_slot[set as usize] = slot;
                busy.push(std::cmp::Reverse((to, slot)));
            }
            if !wide.is_empty() {
                busy.clear();
                let first = self.slots;
                for (from, to, set) in wide {
                    let slot = match busy.peek() {
                        Some(&std::cmp::Reverse((end, slot))) if end <= from => { busy.pop(); slot }
                        _ => { self.slots += 2; self.slots - 2 }
                    };
                    self.set_slot[set as usize] = slot;
                    busy.push(std::cmp::Reverse((to, slot)));
                }
                // One more, to move them all by one.
                self.wide_slots = (first, self.slots);
                self.slots += 1;
            }
        }
        if !self.homes.is_empty() {
            for x in &mut self.set_slot { if *x >= HOME && *x != NONE { *x = *x - HOME + self.slots; } }
        }
        self.callee_used = [self.callee::<R>(0), self.callee::<R>(1)];
    }

    /// A place in the memory of the program for the bundles of this set, if they are those of one value.
    fn find_home(&mut self, is: &Isel, set: u32, order: &mut Vec<(u32, u32)>) -> Option<Home> {
        if order.is_empty() {
            order.extend(self.bundles.iter().enumerate().filter(|(_, x)| x.len != 0).map(|(b, x)| (x.set, b as u32)));
            order.sort_unstable();
        }
        let own = &order[order.partition_point(|o| o.0 < set)..];
        let own = &own[..own.partition_point(|o| o.0 == set)];
        self.tmp.clear();
        for &(_, b) in own { for r in self.slice(b) { self.tmp.push((0, self.ranges[r])); } }
        let v = self.tmp[0].1.v;
        let d = self.def_at[v as usize];
        if d == NONE || self.tmp.iter().any(|(_, r)| r.v != v) { return None; }
        let ranges: Vec<Range> = self.tmp.iter().map(|t| t.1).collect();
        let h = self.seeker.find(is, v, d, is.spans[self.def_block[v as usize] as usize].end, &ranges)?;
        Some(h)
    }

    /// The place in the memory of the program that holds `v` as long as it lives, or NONE.
    #[inline]
    pub fn home_of(&self, v: u32) -> Loc { if self.homes.is_empty() { NONE } else { self.home_of[v as usize] } }

    fn find_pieces(&mut self, is: &Isel) {
        let n = is.vregs.len();
        reset(&mut self.loc, n, NONE);
        self.pieces.clear();
        // The bundle each value is in, to find those with several.
        let owner = &mut self.vstamp;
        reset(owner, n, NONE);
        for (b, x) in self.bundles.iter().enumerate() {
            for r in &self.ranges[x.at as usize..(x.at + x.len) as usize] {
                let o = &mut owner[r.v as usize];
                if *o == NONE { *o = b as u32 } else if *o != b as u32 { *o = NONE - 1; }
            }
        }
        for x in &self.bundles {
            for r in &self.ranges[x.at as usize..(x.at + x.len) as usize] {
                let loc = if x.reg != STACK { x.reg as Loc + x.class as Loc * FLOAT } else if is.vregs[r.v as usize].is_const { REMAT } else { SLOT + self.set_slot[x.set as usize] };
                if self.vstamp[r.v as usize] == NONE - 1 {
                    self.pieces.push(Piece { v: r.v, from: r.from, to: r.to, loc });
                    self.loc[r.v as usize] = PIECES;
                } else {
                    self.loc[r.v as usize] = loc;
                }
            }
        }
        if !self.homes.is_empty() {
            reset(&mut self.home_of, n, NONE);
            for x in &self.bundles {
                if x.len == 0 || x.reg != STACK { continue; }
                let v = self.ranges[x.at as usize].v as usize;
                if !is.vregs[v].is_const && self.set_slot[x.set as usize] >= self.slots { self.home_of[v] = SLOT + self.set_slot[x.set as usize]; }
            }
        }
        if !self.pieces.is_empty() {
            reset(&mut self.piece_at, n, NONE);
            if self.pieces.len() > 1 { self.pieces.sort_unstable_by_key(|p| (p.v, p.from)); }
            for (i, p) in self.pieces.iter().enumerate().rev() { self.piece_at[p.v as usize] = i as u32; }
        }
        if self.simple {
            // Vectors come right behind those that have their two places already.
            if is.vectors && self.globals.iter().any(|&v| is.vregs[v as usize].wide) {
                if self.wide_slots.0 == self.wide_slots.1 { self.wide_slots.0 = self.slots } else { self.slots -= 1 }
                for &v in &self.globals {
                    if !is.vregs[v as usize].wide { continue; }
                    self.loc[v as usize] = SLOT + self.slots;
                    self.slots += 2;
                }
                self.wide_slots.1 = self.slots;
                self.slots += 1;
            }
            for i in 0..self.globals.len() {
                let v = self.globals[i] as usize;
                if is.vregs[v].wide { continue; }
                self.loc[v] = if is.vregs[v].is_const { REMAT } else { self.slots += 1; SLOT + self.slots - 1 };
            }
        }
    }

    /// Where `v` is at a point where it is live. NONE if it never is.
    pub fn at(&self, v: u32, point: u32) -> Loc {
        let l = self.loc[v as usize];
        if l != PIECES { return l; }
        let mut i = self.piece_at[v as usize] as usize;
        loop {
            let p = &self.pieces[i];
            debug_assert!(p.v == v && p.from <= point, "v{v} is not live at {point}");
            if point < p.to { return p.loc; }
            i += 1;
        }
    }

    fn resolve(&mut self, f: &Func, cfg: &Cfg, is: &Isel, frame: Option<u32>) {
        self.moves.clear();
        self.edge_moves.clear();
        // Results of calls arrive in x0 or d0.
        for &i in &self.calls {
            let d = is.code[i as usize].d;
            if d != NONE { self.moves.push(Move { key: (i + 1) * 2 + BEFORE, src: is.vregs[d as usize].float as Loc * FLOAT, dst: self.at(d, i * 2 + 2), c: Con::Num(0) }); }
        }
        let mut i = 0;
        while i < self.pieces.len() {
            let v = self.pieces[i].v;
            let mut j = i;
            while j < self.pieces.len() && self.pieces[j].v == v { j += 1; }
            self.connect(f, cfg, is, i, j);
            if !is.vregs[v as usize].is_const && self.pieces[i..j].iter().any(|p| p.loc >= SLOT) { self.place_store(cfg, is, i, j, frame); }
            i = j;
        }
        for &b in &cfg.order {
            for k in 0..2 {
                let e = is.edges[b as usize][k];
                for &(p, a) in &is.edge_moves[e.start as usize..e.end as usize] {
                    let dst = self.at(p, is.spans[cfg.blocks[b as usize].succ[k] as usize].start * 2);
                    if dst == NONE { continue; }
                    let src = if a.v == NONE { REMAT } else { self.at(a.v, is.spans[b as usize].end * 2 - 1) };
                    let c = if a.v == NONE { a.c } else { is.vregs[a.v as usize].con };
                    if src != dst { self.edge_moves.push(Move { key: b * 2 + k as u32, src, dst, c }); }
                }
            }
        }
        if self.moves.len() > 1 { self.moves.sort_by_key(|m| m.key); }
        if self.edge_moves.len() > 1 { self.edge_moves.sort_by_key(|m| m.key); }
    }

    /// Moves between the pieces `i..j` of one value.
    fn connect(&mut self, f: &Func, cfg: &Cfg, is: &Isel, i: usize, j: usize) {
        let v = self.pieces[i].v;
        let c = is.vregs[v as usize].con;
        for n in i..j {
            let p = self.pieces[n];
            if p.loc >= SLOT { continue; }
            // Something flows into this register from the piece just before...
            let first = self.block_of[(p.from / 2) as usize];
            let start = is.spans[first as usize].start * 2;
            if p.from != start && n > i && self.pieces[n - 1].to == p.from && self.pieces[n - 1].loc != p.loc {
                self.moves.push(Move { key: p.from + BEFORE, src: self.pieces[n - 1].loc, dst: p.loc, c });
            }
            // ... and over the edges into every block that starts in this one.
            let mut at = self.place[first as usize] as usize + (p.from != start) as usize;
            while at < cfg.order.len() {
                let b = cfg.order[at];
                at += 1;
                if is.spans[b as usize].start * 2 >= p.to { break; }
                if self.def_block[v as usize] == b && (b as usize) < f.blocks.len() && !self.is_live_in(v, b) { continue; }
                let preds = cfg.preds(b);
                for (n, &q) in preds.iter().enumerate() {
                    if n > 0 && preds[n - 1] == q { continue; }
                    let src = self.at(v, is.spans[q as usize].end * 2 - 1);
                    if src == p.loc { continue; }
                    for (k, &s) in cfg.succs(q).iter().enumerate() {
                        if s == b { self.edge_moves.push(Move { key: q * 2 + k as u32, src, dst: p.loc, c }); }
                    }
                }
            }
        }
    }

    fn is_live_in(&self, v: u32, b: u32) -> bool {
        let g = self.global[v as usize];
        g != NONE && self.live_in[b as usize * self.words + g as usize / 64] >> (g % 64) & 1 != 0
    }

    /// Writes the slot of the value with pieces `i..j` once, at the cheapest
    /// place that dominates all its time on the stack.
    fn place_store(&mut self, cfg: &Cfg, is: &Isel, i: usize, j: usize, frame: Option<u32>) {
        let v = self.pieces[i].v;
        let slot = self.pieces[i..j].iter().find(|p| p.loc >= SLOT).unwrap().loc;
        let home = self.def_block[v as usize];
        let d = Some(self.def_at[v as usize]).filter(|&d| d != NONE);
        let def_point = match d { Some(k) => k * 2 + 1 + (is.code[k as usize].k == K::Call) as u32, None => is.spans[home as usize].start * 2 };
        if self.at(v, def_point) == slot { return; }
        if slot == self.home_of(v) {
            // What was read from there is there. Else it has to get there at once, see `Homes`.
            let d = d.unwrap();
            if is.code[d as usize].k != K::Slot { self.moves.push(Move { key: (d + 1) * 2 + BEFORE, src: self.at(v, def_point), dst: slot, c: Con::Num(0) }); }
            return;
        }
        let mut x = NONE;
        let mut steps = 0;
        for n in i..j {
            let p = self.pieces[n];
            if p.loc < SLOT { continue; }
            let mut at = self.place[self.block_of[(p.from / 2) as usize] as usize] as usize;
            while at < cfg.order.len() && is.spans[cfg.order[at] as usize].start * 2 < p.to {
                x = if x == NONE { cfg.order[at] } else { cfg.common_dom(x, cfg.order[at]) };
                at += 1;
                steps += 1;
            }
            if steps > 256 { x = home; break; }
        }
        let mut best = home;
        for _ in 0..64 {
            if x == home { break; }
            let start = is.spans[x as usize].start * 2 + (frame == Some(x)) as u32;
            let freq = cfg.blocks[x as usize].freq;
            if self.at(v, start) < SLOT && freq < cfg.blocks[best as usize].freq * 1.01 && (best == home || freq < cfg.blocks[best as usize].freq * 0.99) { best = x; }
            x = cfg.blocks[x as usize].idom;
        }
        let at_start = |b: u32| {
            let s = is.spans[b as usize].start;
            if frame == Some(b) { ((s + 1) * 2 + BEFORE, s * 2 + 1) } else { (s * 2 + AT_START, s * 2) }
        };
        let (key, src) = if best != home { let (k, p) = at_start(best); (k, self.at(v, p)) } else {
            match d {
                Some(k) if is.code[k as usize].k == K::Call => ((k + 1) * 2 + BEFORE, is.vregs[v as usize].float as Loc * FLOAT),
                Some(k) => ((k + 1) * 2 + BEFORE, self.at(v, def_point)),
                None => { let (k, p) = at_start(home); (k, self.at(v, p)) }
            }
        };
        if src != slot { self.moves.push(Move { key, src, dst: slot, c: Con::Num(0) }); }
    }

    fn find_touched<R: RegFile>(&mut self, cfg: &Cfg, is: &Isel) {
        reset(&mut self.touched, cfg.blocks.len(), false);
        let far = |l: Loc| l < REMAT && survives_calls_for::<R>(l);
        if self.callee_used != [0, 0] || self.slots != 0 || !self.homes.is_empty() {
            for x in &self.bundles {
                if x.len == 0 || !far(self.home(x)) { continue; }
                for r in &self.ranges[x.at as usize..(x.at + x.len) as usize] {
                    if x.reg == STACK && is.vregs[r.v as usize].is_const { continue; }
                    let mut at = self.place[self.block_of[(r.from / 2) as usize] as usize] as usize;
                    while at < cfg.order.len() && is.spans[cfg.order[at] as usize].start * 2 < r.to { self.touched[cfg.order[at] as usize] = true; at += 1; }
                }
            }
            for m in &self.moves { if far(m.src) || far(m.dst) { self.touched[self.block_of[(m.key / 2) as usize] as usize] = true; } }
            for m in &self.edge_moves {
                if far(m.src) || far(m.dst) {
                    let (b, k) = (m.key / 2, m.key % 2);
                    let to = cfg.blocks[b as usize].succ[k as usize];
                    self.touched[if cfg.succs(b).len() > 1 && cfg.preds(to).len() == 1 { to } else { b } as usize] = true;
                }
            }
            if self.simple { self.touched[0] = true; }
        }
        for &c in &self.calls { self.touched[self.block_of[c as usize] as usize] = true; }
    }

    /// The register of a bundle, or some slot.
    fn home(&self, x: &Bundle) -> Loc { if x.reg == STACK { SLOT } else { x.reg as Loc + x.class as Loc * FLOAT } }

    /// Whether the frame can be set up at the `K::Frame` of block `s`.
    pub fn frame_ok(&self, cfg: &Cfg, is: &Isel, s: u32) -> bool {
        if self.simple { return false; }
        for &b in &cfg.order { if self.touched[b as usize] && !cfg.dominates(s, b) { return false; } }
        // Nothing in the frame may be live before the prologue itself.
        let at = is.spans[s as usize].start * 2;
        for x in &self.bundles {
            if x.len == 0 || !survives_calls(self.home(x)) || is.vregs[self.ranges[x.at as usize].v as usize].is_const && x.reg == STACK { continue; }
            if self.ranges[x.at as usize..(x.at + x.len) as usize].iter().any(|r| r.from <= at + 1 && r.to > at) { return false; }
        }
        !self.moves.iter().any(|m| m.key / 2 == at / 2)
    }

    /// Registers and slots that hold a value needed on edge `k` out of `b`.
    pub fn needed_on(&self, cfg: &Cfg, is: &Isel, b: u32, k: usize, mut g: impl FnMut(Loc)) {
        let end = is.spans[b as usize].end * 2 - 1;
        let mut use_of = |v: u32| {
            g(self.at(v, end));
            if self.loc[v as usize] == PIECES {
                // The slot may be valid already and read later.
                let mut i = self.piece_at[v as usize] as usize;
                while i < self.pieces.len() && self.pieces[i].v == v { if self.pieces[i].loc >= SLOT { g(self.pieces[i].loc); } i += 1; }
            }
        };
        self.live_into(cfg.blocks[b as usize].succ[k], &mut use_of);
        let e = is.edges[b as usize][k];
        for &(_, a) in &is.edge_moves[e.start as usize..e.end as usize] { if a.v != NONE { use_of(a.v); } }
    }
}

/// Calls `g` on every register an instruction reads.
pub fn each_use(is: &Isel, i: u32, mut g: impl FnMut(u32)) {
    let m = &is.code[i as usize];
    match m.k {
        K::Call => { let c = is.calls[m.n as usize]; for a in &is.pool[c.at as usize..(c.at + c.len) as usize] { if a.v != NONE { g(a.v); } } }
        K::Print => { let p = &is.prints[m.n as usize]; for a in &is.pool[p.at as usize..p.at as usize + p.tys.len()] { g(a.v); } }
        K::Ret => if m.n != NONE { let a = is.pool[m.n as usize]; if a.v != NONE { g(a.v); } },
        _ => for v in [m.a, m.b, m.c] { if v != NONE { g(v); } }
    }
}
