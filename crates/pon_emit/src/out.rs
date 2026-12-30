//! From allocated instructions to machine code: moves, frame, branches,
//! calls, trap stubs.
use crate::NONE;
use crate::cfg::{Cfg, End};
use crate::check::{Ev, Trace};
use crate::enc::*;
use crate::isel::{Con, FLOAT, Isel, K, Mi, Place, STORES, T_BOUNDS, Trap};
use crate::ra::{AT_START, BEFORE, Loc, Move, REMAT, Ra, SLOT};
use crate::table::{Edge, Tables};
use pon_ir::*;
use pon_ssa::Func;

const X16: u32 = 16;
const X17: u32 = 17;
/// Holds addresses of slots that are out of reach, in functions with many.
const X15: u32 = 15;
/// Scratch registers for F64, d30 and d31, and for copies.
const V30: u32 = 30;
const V31: u32 = 31;
const D29: Loc = FLOAT + 29;
const D30: Loc = FLOAT + V30;
const D31: Loc = FLOAT + V31;
const PAGE: u64 = 16384;
/// Farthest that sp may be below the last address touched. A function that is
/// called then touches the stack less than a page, the size of the guard, below.
const UNTOUCHED: u64 = 4096;

/// A branch at `at` to a block, or to the code of an edge or trap.
struct Fix { at: u32, to: u32 }
/// The moves of edge `k` of `b`, away from the main line. `at` is the branch to them, or NONE for a table.
struct Side { at: u32, b: u32, k: usize }
/// `args`: what a bounds check compared, and where it is.
struct Stub { at: u32, trap: u32, args: [(Loc, Con); 2] }
const NOTHING: (Loc, Con) = (REMAT, Con::Num(0));

/// TEMPORARY: parts of the jumps step that are off.
pub(crate) fn off(bit: u32) -> bool { static OFF: std::sync::OnceLock<u32> = std::sync::OnceLock::new(); OFF.get_or_init(|| std::env::var("PON_OFF").ok().and_then(|x| x.parse().ok()).unwrap_or(0)) & bit != 0 }
/// Most instructions of blocks that are written once more in one function, if it is not large.
pub(crate) const MAX_COPIED: usize = 48;
/// A block with the test that ends a loop, and little else, also on the ways out of it (`edge_at`: their moves).
pub(crate) fn worth_copy(cfg: &Cfg, is: &Isel, ra: &Ra, edge_at: &[(u32, u32)], b: u32, table: u32) -> bool {
    let (x, s) = (&cfg.blocks[b as usize], is.spans[b as usize]);
    if x.end != End::Branch || x.cold || x.lp == NONE || table != NONE || s.end - s.start > 5 { return false; }
    let leaves = |s: u32| { let y = &cfg.blocks[s as usize]; y.cold || y.depth < x.depth };
    if !off(4) && !x.succ.iter().any(|&s| leaves(s)) { return false; }
    let inside = ra.moves[ra.moves.partition_point(|m| m.key < s.start * 2)..].iter().take_while(|m| m.key < s.end * 2).count() as u32;
    let edges: u32 = (0..2).filter(|&k| cfg.preds(x.succ[k]).len() > 1).map(|k| { let (from, to) = edge_at[b as usize * 2 + k]; to - from }).sum();
    inside + edges <= 2 && is.code[s.start as usize..s.end as usize].iter().all(|m| matches!(m.k, K::Op | K::Const | K::Slot | K::Branch))
}

/// The end of a panic, at `at`.
#[derive(Clone, Copy)]
struct Tail { at: u32, func: SymId, bounds: bool }

#[derive(Default)]
pub struct Out {
    pub linux: bool,
    pub(super) lse: bool,
    code: Vec<u32>,
    relocs: Vec<Reloc>,
    callers: Vec<Caller>,
    strs: Vec<Vec<u8>>,
    str_of: Vec<u32>,
    fixes: Vec<Fix>,
    sides: Vec<Side>,
    /// Edges back to a loop whose moves were put just above it.
    above: Vec<Side>,
    stubs: Vec<Stub>,
    labels: Vec<u32>,
    /// Where a jump to a block really goes.
    fwd: Vec<u32>,
    edge_at: Vec<(u32, u32)>,
    tables: Tables,
    /// Where tables have their address computed.
    table_at: Vec<u32>,
    /// The places in them have 32 bits, as code may be more than 128 KB away.
    wide: bool,
    /// Per edge, if there is a table or a copy: where its moves are, 0 if they are still to come, or NONE.
    table_sides: Vec<u32>,
    /// Per block, if there is a copy: the block written once more where this one would jump to it, or NONE.
    copies: Vec<u32>,
    /// Per block, once there is one: 1 + the edge whose moves came before its branch, or 0. The other edge leaves out the same ones.
    early: Vec<u8>,
    /// More branches to the moves of an edge, given as `b * 2 + k`.
    side_fixes: Vec<(u32, u32)>,
    /// 0: every conditional branch reaches its target. 1: tbz may not. 2: none may.
    far: u32,
    /// Some branch does not reach.
    bad: bool,
    out_words: u32,
    /// From `Isel`: moves between registers have to take all 16 bytes.
    vectors: bool,
    /// Where values of 16 bytes are on the stack, and by how many words they are moved to be at multiples of 16.
    wide_slots: (u32, u32),
    wide_by: u32,
    /// The last place that is jumped to.
    label: u32,
    in_loop: bool,
    pairs: Vec<(Loc, Loc)>,
    saved: u32,
    /// Bytes below the saved registers: words for printf, spilled values, slots.
    body: u64,
    slot_at: Vec<u64>,
    by_size: Vec<u32>,
    epilogue_at: u32,
    // Parallel moves.
    pend: Vec<Move>,
    readers: Vec<u32>,
    writer: Vec<u32>,
    ready: Vec<u32>,
    /// Calls to the panic routine still to be given their last part.
    panics: Vec<Tail>,
    pub trace: Option<Trace>,
}

impl Out {
    pub fn run(&mut self, f: &Func, cfg: &Cfg, is: &Isel, ra: &Ra, frame: Option<u32>) -> CompiledFn {
        let words = is.code.len() + ra.moves.len() + ra.edge_moves.len();
        self.wide = words > 16000;
        // Four words per instruction and trap is more than any function needs on average.
        self.far = if (words + is.traps.len()) * 4 < 8000 { 0 } else { 1 };
        loop {
            if self.emit(f, cfg, is, ra, frame) { break; }
            assert!(self.far < 2, "function exceeds 128 MB of code");
            self.far += 1;
        }
        let mut unwind = vec![];
        if cleanup() {
            let pop = self.here();
            self.epilogue_at = NONE;
            self.epilogue();
            self.code.pop();
            self.relocs.push(Reloc { at: self.here(), kind: RelocKind::Branch26, target: Target::Runtime(Runtime::Unwind) });
            self.push(B);
            unwind = Platform::host().unwind_sites(&self.code, pop);
        }
        CompiledFn { callers: self.callers.clone(), unwind, frames: vec![], code: Code::Arm64(self.code.clone()), relocs: self.relocs.clone(), strs: std::mem::take(&mut self.strs), tables: f.tables.clone() }
    }

    fn emit(&mut self, f: &Func, cfg: &Cfg, is: &Isel, ra: &Ra, frame: Option<u32>) -> bool {
        self.code.clear();
        self.label = 0;
        self.in_loop = false;
        self.relocs.clear();
        self.callers.clear();
        self.strs.clear();
        self.str_of.clear();
        self.str_of.resize(f.strs.len(), NONE);
        self.fixes.clear();
        self.sides.clear();
        self.above.clear();
        self.stubs.clear();
        self.panics.clear();
        self.table_at.clear();
        self.table_sides.clear();
        self.side_fixes.clear();
        self.early.clear();
        self.labels.clear();
        self.labels.resize(cfg.blocks.len(), NONE);
        self.epilogue_at = NONE;
        self.bad = false;
        self.pend.clear();
        self.readers.clear();
        self.readers.resize((SLOT + ra.slots) as usize, 0);
        self.writer.clear();
        self.writer.resize((SLOT + ra.slots) as usize, NONE);
        if let Some(t) = &mut self.trace { t.clear(); }
        self.edge_at.clear();
        self.edge_at.resize(cfg.blocks.len() * 2, (0, 0));
        let mut i = 0;
        while i < ra.edge_moves.len() {
            let mut j = i;
            while j < ra.edge_moves.len() && ra.edge_moves[j].key == ra.edge_moves[i].key { j += 1; }
            self.edge_at[ra.edge_moves[i].key as usize] = (i as u32, j as u32);
            i = j;
        }

        // Where the frame is set up: nowhere, before anything else, at a
        // block's K::Frame, or at the start of a block.
        let calls = !ra.calls.is_empty();
        self.out_words = is.prints.iter().map(|p| p.tys.len() as u32).max().unwrap_or(0);
        self.vectors = is.vectors;
        self.wide_slots = ra.wide_slots;
        self.wide_by = (self.out_words + ra.wide_slots.0) % 2;
        self.plan_frame(f, is, ra, calls || cleanup());
        let home = if self.saved == 0 && self.body == 0 { None }
            else if cleanup() || is.slot_used.contains(&true) || calls && is.traps.iter().any(|t| t.loc.pos == Pos::CALLER) { Some(0) }
            else if calls { Some(frame.filter(|&s| ra.frame_ok(cfg, is, s)).unwrap_or(0)) }
            else { Some(frame_block(cfg, |b| ra.touched[b as usize]).unwrap_or(0)) };

        self.forward(cfg, is, ra, home);
        let edges = &self.edge_at;
        self.tables.find(cfg, is, ra, home, self.far == 2, |(b, k)| edges[b as usize * 2 + k]);
        self.plan_copies(cfg, is, ra, home);
        if home == Some(0) { self.prologue(); }
        if let Some(t) = &mut self.trace { t.block(0); for &(p, r) in &is.params { if p != NONE { t.push(Ev::Def(p, r)); } } }
        for &(p, src) in &is.params {
            if p == NONE { continue; }
            let dst = ra.at(p, 0);
            if dst != NONE { self.pend.push(Move { key: 0, src, dst, c: Con::Num(0) }); }
        }
        self.moves();

        let mut m = 0;
        let mut flushed = false;
        for (n, &b) in cfg.order.iter().enumerate() {
            let x = &cfg.blocks[b as usize];
            if x.cold && !flushed { flushed = true; self.side_blocks(cfg, ra); }
            self.in_loop = x.lp != NONE;
            if b != 0 && x.depth > 0 && !x.cold && self.fwd[b as usize] == b { self.moves_above(cfg, is, ra, b, n); }
            if b != 0 && let Some(t) = &mut self.trace { t.block(b); }
            // The edge whose moves come first here, if any.
            let sunk = match *cfg.preds(b) {
                [p] if cfg.succs(p).len() == 2 => Some((p, (cfg.blocks[p as usize].succ[1] == b) as u32)),
                _ => None,
            };
            if self.tables.gone[b as usize] { for k in 0..2 { self.table_edge(cfg, (b, k)); } continue; }
            if self.fwd[b as usize] != b {
                if let Some((p, k)) = sunk { self.note(Ev::Rename(p, k)); }
                self.to_edge(x.succ[0], Some((b, 0)));
                continue;
            }
            let next = cfg.order[n + 1..].iter().copied().find(|&c| self.placed(c))
                // Side blocks come between hot and cold ones.
                .filter(|&c| flushed || !cfg.blocks[c as usize].cold).unwrap_or(NONE);
            self.labels[b as usize] = self.label();
            if b != 0 && home == Some(b) && !calls { self.prologue(); }
            if let Some((p, k)) = sunk {
                self.edge(ra, p, k as usize);
                self.note(Ev::Rename(p, k));
            }
            self.body(f, cfg, is, ra, (home, calls), b, next, &mut m);
        }
        self.side_blocks(cfg, ra);
        self.trap_stubs(f, is);
        self.table_words(cfg);
        for (at, e) in std::mem::take(&mut self.side_fixes) { self.bad |= !patch(&mut self.code, at, self.table_sides[e as usize]); }
        for k in 0..self.fixes.len() {
            let Fix { at, to } = self.fixes[k];
            self.bad |= !patch(&mut self.code, at, self.labels[self.fwd[to as usize] as usize]);
        }
        for (n, &at) in self.str_of.iter().enumerate() { if at != NONE { self.strs[at as usize] = f.strs[n].as_bytes().to_vec(); } }
        !self.bad
    }

    /// The instructions of `b`, before `next`. `m` is the next of the moves.
    #[allow(clippy::too_many_arguments)]
    fn body(&mut self, f: &Func, cfg: &Cfg, is: &Isel, ra: &Ra, (home, calls): (Option<u32>, bool), b: u32, next: u32, m: &mut usize) {
        let x = &cfg.blocks[b as usize];
        let framed = |b: u32| home.is_some_and(|h| cfg.dominates(h, b));
        let s = is.spans[b as usize];
        for i in s.start..s.end {
            if *m < ra.moves.len() && ra.moves[*m].key < (i + 1) * 2 {
                for phase in [AT_START, BEFORE] {
                    while *m < ra.moves.len() && ra.moves[*m].key == i * 2 + phase { self.pend.push(ra.moves[*m]); *m += 1; }
                    if !self.pend.is_empty() { self.moves(); }
                }
            }
            let mi = &is.code[i as usize];
            let table = self.tables.at[b as usize];
            if table != NONE && i >= self.tables.list[table as usize].cut && mi.k != K::Branch { continue; }
            match mi.k {
                K::Branch if table != NONE => self.table_jump(cfg, ra, b, i),
                K::Op => self.op(is, ra, mi, i),
                K::Slot => self.slot_op(is, ra, mi, i),
                K::Packet => self.packet(f, is, ra, mi, i),
                K::Copy => self.copy(is, ra, mi, i),
                K::Const => {
                    let loc = ra.at(mi.d, i * 2 + 1);
                    if loc < SLOT { self.make(loc, is.vregs[mi.d as usize].con); self.note(Ev::Def(mi.d, loc)); }
                }
                K::Trap => {
                    let word = mi.enc | if mi.a == NONE { 0 } else { self.read(is, ra, mi.a, i, X16) };
                    let at = self.cond_branch(word);
                    self.stubs.push(Stub { at, trap: mi.n, args: [NOTHING; 2] });
                }
                K::Bounds => {
                    let at = self.cond_branch(mi.enc);
                    let args = is.traps[mi.n as usize].args.map(|a| {
                        if a.v == NONE { return (REMAT, a.c); }
                        let l = ra.at(a.v, i * 2);
                        if l != REMAT { self.note(Ev::Use(a.v, l)); }
                        (l, is.vregs[a.v as usize].con)
                    });
                    self.stubs.push(Stub { at, trap: mi.n, args });
                }
                K::Call => self.call(f, is, ra, mi, i),
                K::Print => self.print(is, ra, mi, i),
                K::Frame => if !cleanup() && calls && home == Some(b) { self.prologue(); },
                K::Jump => {
                    self.edge(ra, b, 0);
                    match self.copies.get(b as usize) {
                        Some(&to) if to != NONE => {
                            self.into_copy(cfg, b);
                            let mut m = ra.moves.partition_point(|m| m.key < is.spans[to as usize].start * 2);
                            self.body(f, cfg, is, ra, (home, calls), to, next, &mut m);
                        }
                        _ => {
                            self.to_edge(x.succ[0], Some((b, 0)));
                            self.jump(x.succ[0], next);
                        }
                    }
                }
                K::Branch => self.branch(cfg, is, ra, mi, i, b, next),
                K::Ret => {
                    if mi.n != NONE {
                        let a = is.pool[mi.n as usize];
                        let src = if a.v == NONE { REMAT } else { ra.at(a.v, i * 2) };
                        let c = if a.v == NONE { a.c } else { is.vregs[a.v as usize].con };
                        let dst = a.float as Loc * FLOAT;
                        self.pend.push(Move { key: 0, src, dst, c });
                        self.moves();
                        self.note(if a.v != NONE { Ev::Use(a.v, dst) } else { Ev::UseConst(a.c, dst) });
                    }
                    if !framed(b) { self.push(RET); } else { self.epilogue(); }
                }
                K::Panic => {
                    let Trap { kind, loc, .. } = is.traps[mi.n as usize];
                    let text = self.str(kind);
                    self.address(0, text);
                    self.panic_at(loc.pos, loc.func, false);
                }
                K::Brk => self.push(brk(1)),
            }
        }
    }

    /// Chooses the short blocks in loops that are written once more instead of a jump to them, such as the end of a loop
    /// that each arm of a `match` goes to. That saves a jump in each turn, and each copy of its branch is predicted alone.
    fn plan_copies(&mut self, cfg: &Cfg, is: &Isel, ra: &Ra, home: Option<u32>) {
        self.copies.clear();
        if cfg.loops.is_empty() || off(1) { return; }
        let mut left = MAX_COPIED.max(is.code.len() / 32);
        let mut next = NONE;
        for &b in cfg.order.iter().rev() {
            if !self.placed(b) { continue; }
            let after = std::mem::replace(&mut next, b);
            let x = &cfg.blocks[b as usize];
            if x.end != End::Jump || x.cold || x.lp == NONE || self.tables.at[b as usize] != NONE { continue; }
            let to = self.fwd[x.succ[0] as usize];
            if to == after || home == Some(to) || !worth_copy(cfg, is, ra, &self.edge_at, to, self.tables.at[to as usize]) { continue; }
            let size = { let s = is.spans[to as usize]; (s.end - s.start) as usize };
            if size > left { continue; }
            left -= size;
            if self.copies.is_empty() {
                self.copies.resize(cfg.blocks.len(), NONE);
                if self.table_sides.is_empty() { self.table_sides.resize(cfg.blocks.len() * 2, NONE); }
            }
            self.copies[b as usize] = to;
        }
    }

    /// Notes that `b` goes on in a copy, through blocks that only jump.
    fn into_copy(&mut self, cfg: &Cfg, mut b: u32) {
        if self.trace.is_none() { return; }
        loop {
            let to = cfg.blocks[b as usize].succ[0];
            self.note(Ev::Into(to));
            self.note(Ev::Rename(b, 0));
            if self.fwd[to as usize] == to { return; }
            b = to;
        }
    }

    /// The moves of an edge are away from the main line, and the branch at `at` goes to them.
    fn side(&mut self, at: u32, b: u32, k: usize) {
        if let Some(place) = self.table_sides.get_mut(b as usize * 2 + k) {
            if *place != NONE { self.side_fixes.push((at, b * 2 + k as u32)); return; }
            *place = 0;
        }
        self.sides.push(Side { at, b, k });
    }

    fn note(&mut self, e: Ev) { if let Some(t) = &mut self.trace { t.push(e); } }
    fn to_edge(&mut self, to: u32, rename: Option<(u32, u32)>) { self.note(Ev::Edge(to, rename)); }
    fn push(&mut self, w: u32) { self.code.push(w); }
    fn here(&self) -> u32 { self.code.len() as u32 }
    fn label(&mut self) -> u32 { self.label = self.here(); self.label }

    // ------------------------------------------------------------ Control flow

    /// Finds blocks that only jump on.
    fn forward(&mut self, cfg: &Cfg, is: &Isel, ra: &Ra, home: Option<u32>) {
        self.fwd.clear();
        self.fwd.extend(0..cfg.blocks.len() as u32);
        for &b in cfg.rpo.iter().rev() {
            let s = is.spans[b as usize];
            let x = &cfg.blocks[b as usize];
            if b == 0 || home == Some(b) || x.end != End::Jump || s.end - s.start != 1 { continue; }
            let (from, to) = self.edge_at[b as usize * 2];
            if from != to { continue; }
            if let &[p] = cfg.preds(b) && cfg.succs(p).len() == 2 {
                let k = (cfg.blocks[p as usize].succ[1] == b) as usize;
                let (from, to) = self.edge_at[p as usize * 2 + k];
                if from != to { continue; }
            }
            let i = ra.moves.partition_point(|m| m.key < s.start * 2);
            if ra.moves.get(i).is_some_and(|m| m.key < s.end * 2) { continue; }
            let to = self.fwd[x.succ[0] as usize];
            if to != b { self.fwd[b as usize] = to; }
        }
        // A jump back may have been resolved before its target was.
        for b in 0..self.fwd.len() {
            let mut t = self.fwd[b];
            let mut steps = 0;
            while self.fwd[t as usize] != t && steps < 64 { t = self.fwd[t as usize]; steps += 1; }
            if self.fwd[t as usize] == t && t != b as u32 { self.fwd[b] = t; }
            else if self.fwd[t as usize] != t { self.fwd[b] = b as u32; }
        }
    }

    /// Emits the moves of an edge here.
    fn edge(&mut self, ra: &Ra, b: u32, k: usize) {
        let (from, to) = self.edge_at[b as usize * 2 + k];
        self.pend.extend_from_slice(&ra.edge_moves[from as usize..to as usize]);
        if self.early.get(b as usize).is_some_and(|&e| e as usize == 2 - k) {
            let (from, to) = self.edge_at[b as usize * 2 + 1 - k];
            let done = &ra.edge_moves[from as usize..to as usize];
            self.pend.retain(|m| !done.iter().any(|d| (d.dst, d.src, d.c) == (m.dst, m.src, m.c)));
        }
        self.moves();
    }

    /// Emits the moves of an edge before the branch at the end of `b`.
    fn hoist(&mut self, ra: &Ra, b: u32, k: usize) {
        self.edge(ra, b, k);
        if self.early.is_empty() { self.early.resize(self.fwd.len(), 0); }
        self.early[b as usize] = 1 + k as u8;
    }

    fn jump(&mut self, to: u32, next: u32) {
        if self.fwd[to as usize] == next { return; }
        self.fixes.push(Fix { at: self.here(), to });
        self.push(B);
    }

    /// Emits a conditional branch with its target to be filled in. Returns
    /// the index of the word to patch.
    fn cond_branch(&mut self, word: u32) -> u32 {
        let is_tbz = word & 0x7E00_0000 == 0x3600_0000;
        if self.far == 2 || self.far == 1 && is_tbz {
            self.push(invert(word) | 2 << 5);
            self.push(B);
        } else {
            self.push(word);
        }
        self.here() - 1
    }

    #[allow(clippy::too_many_arguments)]
    fn branch(&mut self, cfg: &Cfg, is: &Isel, ra: &Ra, mi: &Mi, i: u32, b: u32, next: u32) {
        let x = &cfg.blocks[b as usize];
        let moves = |s: &Out, k: usize| s.edge_at[b as usize * 2 + k].0 != s.edge_at[b as usize * 2 + k].1 && cfg.preds(x.succ[k]).len() > 1;
        let mut has = [moves(self, 0), moves(self, 1)];
        let freq = |k: usize| cfg.blocks[x.succ[k] as usize].freq.min(x.freq);
        let hot = (freq(1) > freq(0)) as usize;
        // Moves can come before the branch if the other way does not mind.
        let mut early = None;
        if !ra.simple {
            for k in [hot, 1 - hot] {
                // On the way out of a loop they are not worth a jump saved.
                if has[k] && early.is_none() && freq(k) * 4.0 >= freq(hot) && self.can_hoist(cfg, is, ra, mi, i, b, k) {
                    self.hoist(ra, b, k);
                    has[k] = false;
                    early = Some(k);
                }
            }
        }
        let above = self.above.iter().find(|s| s.b == b).map(|s| (s.at, s.k));
        let word = mi.enc | if mi.a == NONE { 0 } else { self.read(is, ra, mi.a, i, X16) };
        // Condition for going to successor k.
        let when = |k: usize| if k == 0 { word } else { invert(word) };
        let lab = [self.fwd[x.succ[0] as usize], self.fwd[x.succ[1] as usize]];
        let sunk = |k: usize| cfg.preds(x.succ[k]).len() == 1;
        let rename = |k: usize| if sunk(k) { None } else { Some((b, k as u32)) };
        if !has[0] && !has[1] {
            for k in 0..2 { self.to_edge(x.succ[k], rename(k)); }
            if lab[0] == lab[1] { self.jump(x.succ[0], next); return; }
            // The conditional branch goes to the block that does not follow.
            let k = if lab[0] == next { 1 } else if lab[1] == next { 0 } else { hot };
            let at = self.cond_branch(when(k));
            self.fixes.push(Fix { at, to: x.succ[k] });
            self.jump(x.succ[1 - k], next);
            return;
        }
        if let Some((moves, o)) = above {
            let at = self.cond_branch(when(o));
            self.bad |= !patch(&mut self.code, at, moves);
            self.note(Ev::Side(b, o as u32));
            let k = 1 - o;
            if has[k] { self.edge(ra, b, k); }
            self.to_edge(x.succ[k], rename(k));
            self.jump(x.succ[k], next);
            return;
        }
        // `k` has its moves here, or none; the other is branched to.
        let k = if has[0] && has[1] { hot } else {
            let m = has[1] as usize;
            if lab[m] == next || m == hot { m } else { 1 - m }
        };
        let o = 1 - k;
        let at = self.cond_branch(when(o));
        if has[o] {
            self.note(Ev::Side(b, o as u32));
            self.side(at, b, o);
        } else {
            self.fixes.push(Fix { at, to: x.succ[o] });
            self.to_edge(x.succ[o], rename(o));
        }
        if has[k] { self.edge(ra, b, k); }
        self.to_edge(x.succ[k], rename(k));
        self.jump(x.succ[k], next);
    }

    /// Before `top`, number `n` in the layout: if a conditional branch jumps
    /// back here and needs moves for that, they go right here, and whoever
    /// gets here from above jumps over them. That is one jump for the whole
    /// loop instead of one each time around.
    fn moves_above(&mut self, cfg: &Cfg, is: &Isel, ra: &Ra, top: u32, n: usize) {
        for &p in cfg.preds(top) {
            let x = &cfg.blocks[p as usize];
            if self.labels[p as usize] != NONE || x.cold || x.end != End::Branch || self.tables.gone[p as usize] || self.tables.at[p as usize] != NONE { continue; }
            let k = (self.fwd[x.succ[1] as usize] == top) as usize;
            let (from, to) = self.edge_at[p as usize * 2 + k];
            let freq = |k: usize| cfg.blocks[x.succ[k] as usize].freq;
            if from == to || x.succ[k] != top || x.succ[0] == x.succ[1] || freq(k) < freq(1 - k) { continue; }
            // A copy of `p` may have been first, which has them on the side.
            if self.table_sides.get(p as usize * 2 + k).is_some_and(|&at| at != NONE) { continue; }
            let i = is.spans[p as usize].end - 1;
            if !ra.simple && self.can_hoist(cfg, is, ra, &is.code[i as usize], i, p, k) { continue; }
            let last = cfg.order[..n].iter().rfind(|&&c| self.placed(c));
            let falls = last.is_some_and(|&c| cfg.succs(c).iter().any(|&s| self.fwd[s as usize] == top));
            if falls { self.fixes.push(Fix { at: self.here(), to: top }); self.push(B); }
            if let Some(t) = &mut self.trace { t.enter_side(p, k as u32); }
            let at = self.label();
            self.above.push(Side { at, b: p, k });
            self.edge(ra, p, k);
            self.to_edge(top, Some((p, k as u32)));
            return;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn can_hoist(&self, cfg: &Cfg, is: &Isel, ra: &Ra, mi: &Mi, i: u32, b: u32, k: usize) -> bool {
        let (from, to) = self.edge_at[b as usize * 2 + k];
        let list = &ra.edge_moves[from as usize..to as usize];
        if list.len() > 32 { return false; }
        let test = if mi.a == NONE { NONE } else { ra.at(mi.a, i * 2) };
        let mut ok = !list.iter().any(|m| m.dst == test);
        ra.needed_on(cfg, is, b, 1 - k, |l| ok &= !list.iter().any(|m| m.dst == l));
        ok
    }

    fn side_blocks(&mut self, cfg: &Cfg, ra: &Ra) {
        for Side { at, b, k } in std::mem::take(&mut self.sides) {
            // Side blocks are few and near, but a tbz may still not reach.
            let here = self.label();
            if let Some(at) = self.table_sides.get_mut(b as usize * 2 + k) { *at = here; }
            if at != NONE { self.bad |= !patch(&mut self.code, at, here); }
            if let Some(t) = &mut self.trace { t.enter_side(b, k as u32); }
            self.in_loop = cfg.blocks[b as usize].lp != NONE;
            self.edge(ra, b, k);
            let to = cfg.blocks[b as usize].succ[k];
            self.to_edge(to, Some((b, k as u32)));
            self.jump(to, NONE);
        }
    }

    /// Has a block code of its own?
    fn placed(&self, b: u32) -> bool { self.fwd[b as usize] == b && !self.tables.gone[b as usize] }

    /// Control may take this edge, from the end of a table's block or one that is gone.
    fn table_edge(&mut self, cfg: &Cfg, (b, k): Edge) {
        let to = cfg.blocks[b as usize].succ[k];
        if self.on_the_side(cfg, (b, k)) { self.table_side((b, k)); self.note(Ev::Side(b, k as u32)); }
        else { self.to_edge(to, (cfg.preds(to).len() > 1).then_some((b, k as u32))); }
    }
    /// Does this edge need moves that cannot be where it leads to?
    fn on_the_side(&self, cfg: &Cfg, (b, k): Edge) -> bool {
        let (from, to) = self.edge_at[b as usize * 2 + k];
        from != to && cfg.preds(cfg.blocks[b as usize].succ[k]).len() > 1
    }
    fn table_side(&mut self, e: Edge) {
        let at = &mut self.table_sides[e.0 as usize * 2 + e.1];
        if *at != NONE { return; }
        *at = 0;
        self.sides.push(Side { at: NONE, b: e.0, k: e.1 });
    }

    /// Instead of the branch `i` at the end of `b`.
    fn table_jump(&mut self, cfg: &Cfg, ra: &Ra, b: u32, i: u32) {
        let n = self.tables.at[b as usize] as usize;
        let t = &self.tables.list[n];
        let (v, x, from, other, width) = (t.v, t.bits == 64, t.plan.from, t.plan.other, t.plan.to.len() as u32);
        let mut r = ra.at(v, i * 2 + 1);
        self.note(Ev::Use(v, r));
        if from != 0 {
            let less = if x { from.wrapping_neg() } else { (from as u32).wrapping_neg() as u64 };
            if from < 4096 { self.push(arith_i(SUB, x, from as u32) | r << 5 | X16); }
            else if less < 4096 { self.push(arith_i(ADD, x, less as u32) | r << 5 | X16); }
            else { mov_imm(&mut self.code, X16, from); self.push(sh(SUB, x, LSL, 0) | X16 << 16 | r << 5 | X16); }
            r = X16;
        }
        if width <= 4096 { self.push(arith_i(SUBS, x, width - 1) | r << 5 | 31); }
        else { mov_imm(&mut self.code, X17, width as u64 - 1); self.push(sh(SUBS, x, LSL, 0) | X17 << 16 | r << 5 | 31); }
        let at = self.cond_branch(b_cond(HI));
        if self.table_sides.is_empty() { self.table_sides.resize(cfg.blocks.len() * 2, NONE); }
        if self.on_the_side(cfg, other) {
            self.table_sides[other.0 as usize * 2 + other.1] = 0;
            self.sides.push(Side { at, b: other.0, k: other.1 });
        }
        else { self.fixes.push(Fix { at, to: cfg.blocks[other.0 as usize].succ[other.1] }); }
        for j in 0..width as usize {
            let e = self.tables.list[n].plan.to[j];
            if (j == 0 || self.tables.list[n].plan.to[j - 1] != e) && self.on_the_side(cfg, e) { self.table_side(e); }
        }
        self.table_at.push(self.here());
        self.table_at.push(n as u32);
        self.push(ADR | X17);
        self.push(mem_index(mem_op(if self.wide { 2 } else { 1 }, false, 2), UXTW, true) | r << 16 | X17 << 5 | X16);
        self.push(sh(ADD, true, LSL, 2) | X16 << 16 | X17 << 5 | X17);
        self.push(BR | X17 << 5);
        for k in 0..2 { self.table_edge(cfg, (b, k)); }
    }

    /// The tables, after the code: how many words from the table to go.
    fn table_words(&mut self, cfg: &Cfg) {
        for at in std::mem::take(&mut self.table_at).chunks(2) {
            let (here, t) = (self.here(), &self.tables.list[at[1] as usize]);
            let far = here - at[0];
            self.bad |= far >= 1 << 18;
            self.code[at[0] as usize] |= (far & 0x3FFFF) << 5;
            let mut half = None;
            for &(b, k) in &t.plan.to {
                let to = match self.table_sides[b as usize * 2 + k] {
                    NONE => self.labels[self.fwd[cfg.blocks[b as usize].succ[k] as usize] as usize],
                    at => at,
                };
                let to = to as i32 - here as i32;
                if self.wide { self.code.push(to as u32); continue; }
                self.bad |= to < i16::MIN as i32;
                let to = to as u32 & 0xFFFF;
                half = match half { None => Some(to), Some(low) => { self.code.push(low | to << 16); None } };
            }
            if let Some(low) = half { self.code.push(low); }
        }
    }

    // ------------------------------------------------------------ Moves

    /// The stack word of a slot.
    fn word(&self, slot: Loc) -> u32 { self.out_words + slot - SLOT }

    /// Loads or stores `reg`, of either class. Overwrites x17, or x15 for a
    /// store, if the slot is out of reach.
    fn spill(&mut self, load: bool, reg: Loc, slot: Loc) {
        let mut w = self.word(slot);
        let float = reg >= FLOAT;
        let op = if self.is_wide(slot) {
            debug_assert!(float);
            w += self.wide_by;
            let op = if load { LDR_Q } else { STR_Q };
            if let Some(enc) = mem_at(op, w as i64 * 8) { self.memory(enc | SP << 5 | reg % FLOAT); return; }
            op
        } else {
            if w < 4096 { self.stack(load, reg, w); return; }
            mem_op(3, float, load as u32)
        };
        let at = if !load { X15 } else if float { X17 } else { reg };
        mov_imm(&mut self.code, at, w as u64 * 8);
        self.push(mem_index(op, UXTX, false) | at << 16 | SP << 5 | reg % FLOAT);
    }

    fn is_wide(&self, slot: Loc) -> bool { (self.wide_slots.0..self.wide_slots.1).contains(&(slot - SLOT)) }

    /// Loads or stores one of the first 4096 stack words.
    fn stack(&mut self, load: bool, reg: Loc, w: u32) {
        self.memory(mem_op(3, reg >= FLOAT, load as u32) | 0x3900_0000 | w << 10 | SP << 5 | reg % FLOAT);
    }

    /// Emits an instruction, together with the one before if both are loads or
    /// both stores of neighbours and nothing jumps in between.
    fn memory(&mut self, word: u32) {
        // Loads and stores have 1 in bit 27 and 0 in bit 25.
        // On M4 a pair can delay a load that follows a store to the same address.
        if !self.in_loop && word & 0x0A00_0000 == 0x0800_0000 && self.here() > self.label && let Some(last) = self.code.last_mut() && let Some(both) = pair_up(*last, word) { *last = both; return; }
        self.push(word);
    }

    /// Puts a constant into a register of either class. Overwrites x17 for some F64.
    fn make(&mut self, reg: Loc, c: Con) {
        match c {
            Con::Num(0) if reg >= FLOAT => self.push(FZERO | reg - FLOAT),
            Con::Num(c) if reg >= FLOAT => match fmov_imm(c) {
                Some(w) => self.push(w | reg - FLOAT),
                None => { mov_imm(&mut self.code, X17, c); self.push(FMOV_DX | X17 << 5 | reg - FLOAT); }
            },
            Con::Num(c) => mov_imm(&mut self.code, reg, c),
            Con::Slot(s, off) => { let at = self.slot_offset(Place { slot: s, off: off as i64 }); self.add_sp(reg, at); }
            Con::Str(s) => { let t = self.str(s); self.address(reg, t); }
            Con::Table(n) => self.address(reg, Target::Table(n)),
            Con::Func(s) => self.address(reg, Target::Func(SymId(s))),
        }
    }

    /// `Func::strs[n]`, which is filled in at the end.
    fn str(&mut self, n: u32) -> Target {
        if self.str_of[n as usize] == NONE {
            self.str_of[n as usize] = self.strs.len() as u32;
            self.strs.push(vec![]);
        }
        Target::Str(self.str_of[n as usize])
    }

    /// Distance from sp.
    fn slot_offset(&self, p: Place) -> i64 { (self.slot_at[p.slot as usize] as i64).wrapping_add(p.off) }

    fn add_sp(&mut self, reg: u32, at: i64) {
        match at as u64 {
            v if v < 4096 => self.push(add_imm(true, reg, SP, v as u32)),
            v if v < 1 << 24 => {
                self.push(add_imm(true, reg, SP, (v >> 12) as u32 | 1 << 12));
                if v & 0xFFF != 0 { self.push(add_imm(true, reg, reg, v as u32 & 0xFFF)); }
            }
            v => { mov_imm(&mut self.code, reg, v); self.push(add_ext(reg, SP, reg, UXTX, 0)); }
        }
    }

    fn mv(&mut self, dst: Loc, src: Loc, c: Con) {
        self.note(Ev::Move(dst, src, c));
        let float = |l: Loc| (FLOAT..SLOT).contains(&l);
        if dst < SLOT {
            match src {
                REMAT => self.make(dst, c),
                s if s >= SLOT => self.spill(true, dst, s),
                s => self.push(match (float(dst), float(s)) {
                    (false, false) => mov(dst, s),
                    (true, true) if self.vectors => mov_q(dst - FLOAT, s - FLOAT),
                    (true, true) => FMOV | (s - FLOAT) << 5 | dst - FLOAT,
                    (true, false) => FMOV_DX | s << 5 | dst - FLOAT,
                    (false, true) => FMOV_XD | (s - FLOAT) << 5 | dst,
                }),
            }
            return;
        }
        let from = match src {
            s if s >= SLOT && s != REMAT && self.is_wide(s) => { self.spill(true, D31, s); D31 }
            REMAT if c == Con::Num(0) => ZR,
            REMAT => { self.make(X17, c); X17 }
            s if s >= SLOT => { self.spill(true, X17, s); X17 }
            s => s,
        };
        self.spill(false, from, dst);
    }

    /// Carries out the moves in `pend` as if all at once. Uses x17, and x16 or
    /// d31 for cycles.
    fn moves(&mut self) {
        if self.pend.is_empty() { return; }
        self.pend.retain(|m| m.src != m.dst);
        for (i, m) in self.pend.iter().enumerate() {
            if m.src != REMAT { self.readers[m.src as usize] += 1; }
            debug_assert!(self.writer[m.dst as usize] == NONE, "two moves to {}", m.dst);
            self.writer[m.dst as usize] = i as u32;
        }
        self.ready.clear();
        for (i, m) in self.pend.iter().enumerate() { if self.readers[m.dst as usize] == 0 { self.ready.push(i as u32); } }
        let mut left = self.pend.len();
        let mut scan = 0;
        while left != 0 {
            while let Some(i) = self.ready.pop() {
                let m = self.pend[i as usize];
                self.mv(m.dst, m.src, m.c);
                self.writer[m.dst as usize] = NONE;
                left -= 1;
                if m.src == REMAT { continue; }
                self.readers[m.src as usize] -= 1;
                let w = self.writer[m.src as usize];
                if self.readers[m.src as usize] == 0 && w != NONE { self.ready.push(w); }
            }
            if left == 0 { break; }
            // Only cycles are left. Free the destination of one move.
            while self.writer[self.pend[scan].dst as usize] != scan as u32 { scan += 1; }
            let l = self.pend[scan].dst;
            let free = if (FLOAT..SLOT).contains(&l) { D31 } else { X16 };
            self.mv(free, l, Con::Num(0));
            for m in &mut self.pend { if m.src == l && self.writer[m.dst as usize] != NONE { m.src = free; self.readers[free as usize] += 1; self.readers[l as usize] -= 1; } }
            self.ready.push(scan as u32);
        }
        self.pend.clear();
    }

    // ------------------------------------------------------------ Instructions

    /// The register that holds `v` for instruction `i`, loading it into
    /// `scratch` if need be. Its number within its class.
    fn read(&mut self, is: &Isel, ra: &Ra, v: u32, i: u32, scratch: Loc) -> u32 {
        let l = ra.at(v, i * 2);
        let r = if l < SLOT { l } else { self.mv(scratch, l, is.vregs[v as usize].con); scratch };
        self.note(Ev::Use(v, r));
        r % FLOAT
    }

    // Larger groups amortize the horizontal sum and loop control.
    // v23 holds a repeated load, v24..27 are the expression stack, v28 the running sum, v29..31
    // broadcast operands or the increasing index vector and its step.
    fn expression(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32, lane: Ty, store: bool, bytes: u8, e: pon_ssa::Expr) {
        use pon_ssa::Lane::*;
        let log = lane.size().ilog2();
        let float = lane.is_float();
        for (token, v, d) in [(ScalarB, m.b, 29), (ScalarC, m.c, 30)] {
            if !e.0.contains(&token) { continue }
            let r = self.read(is, ra, v, i, if float { FLOAT + d } else { X16 });
            self.push(dup_lane(log, float, d, r));
        }
        let index = e.0.contains(&Index);
        if index {
            let r = self.read(is, ra, m.c, i, X16);
            self.push(dup_lane(3, false, V30, r));
            self.push(arith_i(ADD, true, 1) | r << 5 | X17);
            self.push(insert_high_d(V30, X17));
            self.push(movz(true, X17, 2, 0));
            self.push(dup_lane(3, false, V31, X17));
            self.note(Ev::Kill(X17));
        }
        // Preserve a repeated input until the last use in this packet.
        let reuse = e.0.iter().filter(|&&x| x == A).count() > 1;
        let packets = i64::from(bytes.div_ceil(16));
        let load = if bytes == 8 { mem_op(3, true, 1) } else { LDR_Q };
        for k in 0..packets {
            if reuse {
                let r = self.read(is, ra, m.a, i, X16);
                self.push(mem_at(load, k * 16).unwrap() | r << 5 | 23);
            }
            let mut stack = [0; 4];
            let mut top = 0;
            for token in e.0 {
                let r = match token {
                    End => break,
                    ScalarB => 29, ScalarC | Index => 30,
                    A if reuse => 23,
                    A | B | C | Next | Skip => {
                        let v = match token { B => m.b, C => m.c, _ => m.a };
                        let r = self.read(is, ra, v, i, X16);
                        let shift = match token { Next => 1, Skip => 2, _ => 0 };
                        let off = k * 16 + (shift << log);
                        let d = 24 + top as u32;
                        self.push(mem_at(load, off).unwrap() | r << 5 | d);
                        d
                    }
                    _ => {
                        top -= 2;
                        let d = 24 + top as u32;
                        self.push(lane_op(token, log, float, d, stack[top], stack[top + 1]));
                        d
                    }
                };
                stack[top] = r;
                top += 1;
            }
            let r = stack[0];
            if store {
                let dst = self.read(is, ra, m.a, i, X16);
                self.push(mem_at(STR_Q, k * 16).unwrap() | dst << 5 | r);
            } else if k == 0 {
                self.push(lane_op(Or, log, false, 28, r, r));
            } else {
                self.push(lane_op(Add, log, false, 28, 28, r));
            }
            if index && k + 1 < packets { self.push(lane_op(Add, log, false, V30, V30, V31)) }
        }
        if !store {
            let (l, r) = self.target(is, ra, m.d, i);
            self.push(sum_lanes(log, bytes == 8, 28, 28));
            self.push((if log == 3 { FMOV_XD } else { FMOV_WS }) | 28 << 5 | r);
            self.finish(m.d, l, r);
        }
    }

    // v30 and v31 are reserved. Consume each address before fetching the
    // next so even a three-address operation needs only one reload register.
    fn packet(&mut self, f: &Func, is: &Isel, ra: &Ra, m: &Mi, i: u32) {
        use pon_ssa::Packet::*;
        let node = f.nodes[m.n as usize];
        if let pon_ssa::Op::Vector { bytes, e, lane, store, .. } = node.op { return self.expression(is, ra, m, i, lane, store, bytes, e) }
        let pon_ssa::Op::Packet { kind, lane, .. } = node.op else { unreachable!() };
        let float = lane.is_float();
        let wide = lane.bits() == 64;
        if let Count(op) = kind && lane.size() == 1 { return self.count_bytes(is, ra, m, i, op, lane.is_signed()) }
        if kind == Fill {
            let r = self.read(is, ra, m.b, i, if float { D31 } else { X16 });
            self.push(dup_lane(lane.size().ilog2(), float, V30, r));
        } else {
            let r = self.read(is, ra, if kind.stores() { m.b } else { m.a }, i, X16);
            self.push(0x3dc0001e | r << 5); // ldr q30
            if m.enc != 0 {
                self.push(0x6ea02bde); // uaddlp v30.2d, v30.4s
                for k in 1..m.enc {
                    self.push(0x3dc0001f | r << 5 | k << 10);
                    self.push(0x6ea06bfe); // uadalp v30.2d, v31.4s
                }
            }
        }
        match kind {
            Fill | Copy => {}
            Sum => self.push(if wide || m.enc != 0 { 0x5ef1bbde } else if node.ty.bits() == 64 { 0x6eb03bde } else { 0x4eb1bbde }),
            Min | Max => self.push(0x4eb0abde | ((kind == Min) as u32) << 16 | (!lane.is_signed() as u32) << 29),
            Count(op) => {
                let r = self.read(is, ra, m.b, i, X16);
                let log = lane.size().ilog2();
                self.push(dup_lane(log, false, 31, r));
                let size = (wide as u32) << 22;
                let unsigned = (!lane.is_signed() as u32) << 29;
                self.push(match op {
                    CmpOp::Eq | CmpOp::Ne => 0x6ebf8fde,
                    CmpOp::Gt | CmpOp::Le => 0x4ebf37de | unsigned,
                    CmpOp::Ge | CmpOp::Lt => 0x4ebf3fde | unsigned,
                } | size);
                if matches!(op, CmpOp::Ne | CmpOp::Le | CmpOp::Lt) { self.push(0x6e205bde) }
                self.push(0x6ea0bbde | size); // negate masks to ones
                self.push(sum_lanes(log, false, 30, 30));
            }
        }
        if kind.stores() {
            let r = self.read(is, ra, m.a, i, X16);
            self.push(0x3d80001e | r << 5);
        } else {
            let (l, r) = self.target(is, ra, m.d, i);
            self.push(if node.ty.bits() == 64 { 0x9e6603c0 } else { 0x1e2603c0 } | r);
            self.finish(m.d, l, r);
        }
    }

    /// How many of 16 bytes, or of `enc` times 16, are `op` to a number. For more than 16 also v24, v28 and v29 are free.
    fn count_bytes(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32, op: CmpOp, signed: bool) {
        let (than, sum, mask) = if m.enc == 0 { (V31, V30, V30) } else { (29, 28, 24) };
        let r = self.read(is, ra, m.b, i, X16);
        self.push(dup_lane(0, false, than, r));
        let r = self.read(is, ra, m.a, i, X16);
        for k in 0..m.enc.max(1) {
            let d = if k == 0 { sum } else { mask };
            self.push(0x3dc0_0000 | k << 10 | r << 5 | d);
            let (word, flip) = match op { CmpOp::Eq | CmpOp::Ne => (0x6e20_8c00, false), CmpOp::Gt => (0x4e20_3400, false), CmpOp::Ge => (0x4e20_3c00, false), CmpOp::Lt => (0x4e20_3400, true), CmpOp::Le => (0x4e20_3c00, true) };
            let unsigned = (!signed && !matches!(op, CmpOp::Eq | CmpOp::Ne)) as u32;
            let (x, y) = if flip { (than, d) } else { (d, than) };
            self.push(word | unsigned << 29 | y << 16 | x << 5 | d);
            if op == CmpOp::Ne { self.push(0x6e20_5800 | d << 5 | d); } // mvn
            if k != 0 { self.push(lane_op(pon_ssa::Lane::Add, 0, false, sum, sum, d)); }
        }
        self.push(0x6e20_b800 | sum << 5 | sum); // negate masks to ones
        self.push(0x4e31_b800 | sum << 5 | sum); // addv b, v.16b: at most 64
        let (l, r) = self.target(is, ra, m.d, i);
        self.push(FMOV_WS | sum << 5 | r);
        self.finish(m.d, l, r);
    }

    fn op(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32) {
        let mut w = m.enc;
        let store = m.fl & STORES != 0;
        let fields = [(m.a, 5), (m.b, 16), (m.c, if store { 0 } else { 10 })];
        let mut ready = true;
        for (v, at) in fields {
            if v == NONE { continue; }
            let l = ra.at(v, i * 2);
            ready &= l < SLOT;
            w |= l % FLOAT << at;
            if ready { self.note(Ev::Use(v, l)); }
        }
        if !ready { w = self.fetch(is, ra, m, i, fields); }
        if w == NONE || m.d == NONE { if w != NONE { self.memory(w); } return; }
        let (l, r) = self.target(is, ra, m.d, i);
        self.memory(w | r % FLOAT);
        self.finish(m.d, l, r);
    }

    /// The instruction for `op` if some operands are not in registers.
    /// NONE if nothing is left to do.
    #[cold]
    fn fetch(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32, fields: [(u32, u32); 3]) -> u32 {
        let mut w = m.enc;
        let store = m.fl & STORES != 0;
        let away = |v: u32| v != NONE && !is.vregs[v as usize].float && ra.at(v, i * 2) >= SLOT;
        if away(m.a) && away(m.b) && away(m.c) {
            let (a, b) = (self.read(is, ra, m.a, i, X16), self.read(is, ra, m.b, i, X17));
            if store {
                // [a, b] = c with everything in memory.
                let by = if m.enc >> 12 & 1 != 0 { mem_log(m.enc) } else { 0 };
                self.push(add_ext(X16, a, b, m.enc >> 13 & 7, by));
                self.note(Ev::Kill(X16));
                let c = self.read(is, ra, m.c, i, X17);
                self.push(mem_at(m.enc & 0xC4C0_0000, 0).unwrap() | X16 << 5 | c);
                return NONE;
            }
            // d = c +- a * b with everything in memory.
            self.push((m.enc & !0x8000) | 31 << 10 | b << 16 | a << 5 | X16);
            self.note(Ev::Kill(X16));
            let c = self.read(is, ra, m.c, i, X17);
            w = sh(if m.enc & 0x8000 != 0 { SUB } else { ADD }, m.enc >> 31 != 0, 0, 0) | X16 << 16 | c << 5;
        } else {
            let mut free = [X16, D31];
            let mut regs = [(NONE, 0u32); 3];
            // F64 first: to make one may take x17.
            for float in [true, false] {
                for (k, (v, at)) in fields.into_iter().enumerate() {
                    if v == NONE || is.vregs[v as usize].float != float { continue; }
                    let r = match regs.iter().find(|r| r.0 == v) {
                        Some(r) => r.1,
                        None => {
                            let free = &mut free[float as usize];
                            let r = self.read(is, ra, v, i, *free);
                            if r == *free % FLOAT { *free = if float { if *free == D31 { D30 } else { D29 } } else { X17 }; }
                            r
                        }
                    };
                    regs[k] = (v, r);
                    w |= r << at;
                }
            }
        }
        w
    }

    /// Where a result belongs, and the register to compute it in.
    fn target(&self, is: &Isel, ra: &Ra, d: u32, i: u32) -> (Loc, Loc) {
        let l = ra.at(d, i * 2 + 1);
        (l, if l < SLOT { l } else if is.vregs[d as usize].float { D31 } else { X16 })
    }
    fn finish(&mut self, d: u32, l: Loc, r: Loc) {
        self.note(Ev::Def(d, r));
        if l >= SLOT { self.mv(l, r, Con::Num(0)); }
    }

    /// A load or store in a slot.
    fn slot_op(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32) {
        let at = self.slot_offset(is.places[m.n as usize]);
        let value = if m.fl & STORES == 0 { NONE } else if m.c == NONE { ZR }
            else { self.read(is, ra, m.c, i, if is.vregs[m.c as usize].float { D31 } else { X16 }) };
        let (enc, base) = match mem_at(m.enc, at) {
            Some(enc) => (enc, SP),
            None => {
                // As much as possible in the instruction itself.
                let low = at & 0xFFF & !((1 << mem_log(m.enc)) - 1);
                self.add_sp(X17, at - low);
                (mem_at(m.enc, low).unwrap(), X17)
            }
        };
        if value != NONE { self.memory(enc | base << 5 | value); return; }
        let (l, r) = self.target(is, ra, m.d, i);
        self.memory(enc | base << 5 | r % FLOAT);
        self.finish(m.d, l, r);
    }

    /// The places are the same or do not overlap, so the parts can be copied
    /// one after the other, and some bytes twice.
    fn copy(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32) {
        let c = is.copies[m.n as usize];
        let size = c.size as i64;
        let mut sides = [(0, 0i64); 2];
        for (side, (p, v, scratch)) in sides.iter_mut().zip([(c.from, m.b, X17), (c.to, m.a, X16)]) {
            let (base, at) = if v == NONE { (SP, self.slot_offset(p)) } else { (self.read(is, ra, v, i, scratch), p.off) };
            // All parts must be in reach, those at odd offsets too.
            let direct = at == 0 || at > 0 && at & 15 == 0 && at + size <= if size & 15 == 0 { 1024 } else { 256 };
            *side = if direct { (base, at) } else {
                if base == SP { self.add_sp(scratch, at) }
                else if at >= 0 { self.push(add_imm(true, scratch, base, at as u32)) }
                else { self.push(sub_imm(true, scratch, base, -at as u32)) }
                self.note(Ev::Kill(scratch));
                (scratch, 0)
            };
        }
        let one = |s: &mut Out, log: u32, at: i64| for ((base, off), load) in sides.into_iter().zip([1, 0]) {
            s.push(mem_at(mem_op(log, true, load | if log == 4 { 2 } else { 0 }), off + at).unwrap() | base << 5 | V31);
        };
        let mut at = 0;
        while size - at >= 32 {
            for ((base, off), op) in sides.into_iter().zip([LDR_Q, STR_Q]) {
                let part = |r: u32, more: i64| mem_at(op, off + at + more).unwrap() | base << 5 | r;
                self.push(pair_up(part(V30, 0), part(V31, 16)).unwrap());
            }
            at += 32;
        }
        if size - at >= 16 { one(self, 4, at); at += 16; }
        let left = size - at;
        if left == 0 { return; }
        // One more, which may reach back over bytes done before.
        let log = (left as u64).next_power_of_two().ilog2();
        if left == 1 << log || size >= 1 << log { one(self, log, size - (1 << log)); return; }
        for log in (0..4).rev() { if left & 1 << log != 0 { one(self, log, at); at += 1 << log; } }
    }

    fn call(&mut self, f: &Func, is: &Isel, ra: &Ra, m: &Mi, i: u32) {
        let c = is.calls[m.n as usize];
        let pend = &mut self.pend;
        c.args(&is.pool, |a, dst| {
            let (src, c) = if a.v == NONE { (REMAT, a.c) } else { (ra.at(a.v, i * 2), is.vregs[a.v as usize].con) };
            pend.push(Move { key: 0, src, dst, c });
        });
        self.moves();
        c.args(&is.pool, |a, r| self.note(if a.v != NONE { Ev::Use(a.v, r) } else { Ev::UseConst(a.c, r) }));
        match c.target {
            Some(Target::Runtime(Runtime::FormatF64 | Runtime::FormatInt)) => mov_imm(&mut self.code, 2, c.more as u64),
            Some(Target::Runtime(Runtime::PanicBytes)) => {
                let loc = is.traps[c.more as usize].loc;
                self.position(loc.pos);
                self.fn_line(f, loc.func);
            }
            _ => {}
        }
        match c.target {
            Some(t @ Target::Func(_)) if c.more != 0 => {
                self.branch_link(t);
                let pon_ssa::Op::Call { caller, .. } = f.node(pon_ssa::Value(c.more - 1)).op else { unreachable!() };
                self.callers.push(Caller { at: self.here() * 4, func: caller.func, pos: caller.pos });
            }
            Some(t) => self.branch_link(t),
            None if c.more != 0 => {
                let pon_ssa::Op::Atomic { op, ty, args } = f.node(pon_ssa::Value(c.more - 1)).op else { unreachable!() };
                let order = |i| match f.args(args).get(i).map(|&v| f.node(v).op) {
                    Some(pon_ssa::Op::Const(bits)) => bits, _ => 4,
                };
                pon_codegen::atomic::emit(&mut self.code, self.lse, op, ty, order(op.inputs()), order(op.inputs() + 1));
            }
            None => { let mut at = 0; c.args(&is.pool, |_, r| if r < FLOAT { at = r }); self.push(BLR | at << 5) }
        }
        self.note(if c.is_light() { Ev::ClobberLight } else { Ev::Clobber });
        if m.d != NONE { self.note(Ev::Def(m.d, is.vregs[m.d as usize].float as Loc * FLOAT)); }
    }

    fn print(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32) {
        let p = &is.prints[m.n as usize];
        let mut float = None;
        for (k, &ty) in p.tys.iter().enumerate() {
            let v = is.pool[p.at as usize + k].v;
            if ty == Ty::F64 {
                let r = self.read(is, ra, v, i, D31);
                self.stack(false, r + FLOAT, k as u32);
                float = Some(r);
                continue;
            }
            let mut r = self.read(is, ra, v, i, X16);
            if ty == Ty::Bool {
                self.push(subs_imm(false, ZR, r, 0));
                self.note(Ev::Kill(X16));
                let no = self.string(b"false");
                self.address(X16, no);
                let yes = self.string(b"true");
                self.address(X17, yes);
                self.push(csel(true, X16, X17, X16, NE));
                r = X16;
            }
            self.stack(false, r, k as u32);
        }
        if self.linux {
            // AAPCS64 variadic args: up to 7 ints in x1..x7, float in d0, 8th int on [sp].
            let mut xi = 1u32;
            for (k, &ty) in p.tys.iter().enumerate() {
                if ty == Ty::F64 {
                    self.stack(true, FLOAT, k as u32);
                } else if xi <= 7 {
                    self.stack(true, xi, k as u32);
                    xi += 1;
                } else {
                    self.stack(true, X16, k as u32);
                    self.stack(false, X16, 0);
                }
            }
            let text = self.string(&p.fmt);
            if float.is_some() {
                self.address(X16, text);
                let nan = self.string(&p.nan);
                self.address(X17, nan);
                self.push(FCMP); // fcmp d0, d0
                self.push(csel(true, 0, X17, X16, VS));
            } else {
                self.address(0, text);
            }
        } else {
            let text = self.string(&p.fmt);
            if let Some(r) = float {
                // Rust writes NaN in its own way.
                self.address(X16, text);
                let nan = self.string(&p.nan);
                self.address(X17, nan);
                self.push(FCMP | r << 16 | r << 5);
                self.push(csel(true, 0, X17, X16, VS));
            } else {
                self.address(0, text);
            }
        }
        self.branch_link(Target::Import(Import::Printf));
        self.push(0x36f8_0040); // tbz w0, #31, .+8
        self.branch_link(Target::Runtime(Runtime::PrintError));
        self.note(Ev::Clobber);
    }

    fn address(&mut self, reg: u32, target: Target) {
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
        let n = self.strs.len();
        for k in n.saturating_sub(4)..n { if self.strs[k] == s { return Target::Str(k as u32); } }
        self.strs.push(s.to_vec());
        Target::Str(n as u32)
    }

    // ------------------------------------------------------------ Panics

    /// Loads the location and joins the code shared by all panics of this
    /// kind from `func`.
    fn panic_at(&mut self, pos: Pos, func: SymId, bounds: bool) {
        self.position(pos);
        self.panics.push(Tail { at: self.here(), func, bounds });
        self.push(B);
    }

    fn position(&mut self, pos: Pos) {
        if pos == Pos::CALLER {
            if self.pairs.first() == Some(&(FP, LR)) {
                self.push(ldr_x(12, FP, 1));
                self.push(ldr_x(8, FP, 0));
            } else {
                self.push(mov(12, LR));
                self.push(mov(8, FP));
            }
            self.branch_link(Target::Runtime(Runtime::FindCaller));
            return
        }
        mov_imm(&mut self.code, 1, pos.line as u64);
        mov_imm(&mut self.code, 2, pos.col as u64);
    }

    fn fn_line(&mut self, f: &Func, func: SymId) {
        self.address(3, if func == f.sym { Target::FnLine } else { Target::FnLineOf(func) });
    }

    /// Puts what a failed bounds check compared into x0 and x4.
    fn bounds_args(&mut self, args: [(Loc, Con); 2]) {
        for ((src, c), dst) in args.into_iter().zip([0, 4]) { self.pend.push(Move { key: 0, src, dst, c }); }
        // These moves are on no path that the checker follows.
        let trace = self.trace.take();
        self.moves();
        self.trace = trace;
    }

    fn trap_stubs(&mut self, f: &Func, is: &Isel) {
        // Stubs with the same number and place are the same.
        let mut made: Vec<u32> = vec![NONE; is.traps.len()];
        let mut stubs = std::mem::take(&mut self.stubs);
        for s in &stubs {
            let Trap { kind, loc, .. } = is.traps[s.trap as usize];
            if made[s.trap as usize] == NONE {
                made[s.trap as usize] = self.label();
                if kind == T_BOUNDS { self.bounds_args(s.args) } else { mov_imm(&mut self.code, 0, kind as u64) }
                self.panic_at(loc.pos, loc.func, kind == T_BOUNDS);
            }
            self.bad |= !patch(&mut self.code, s.at, made[s.trap as usize]);
        }
        stubs.clear();
        self.stubs = stubs;
        // The usual case: all panics belong to this function. Group by callee in first-seen order
        // (not by `SymId.0`, which depends on daemon history).
        let mut seen = Vec::new();
        for p in &self.panics {
            if !seen.contains(&p.func) { seen.push(p.func); }
        }
        self.panics.sort_by_key(|p| (p.func != f.sym, seen.iter().position(|&s| s == p.func).unwrap(), p.bounds));
        let mut i = 0;
        while i < self.panics.len() {
            let Tail { func, bounds, .. } = self.panics[i];
            let same = |p: &Tail| (p.func, p.bounds) == (func, bounds);
            if i == 0 && self.panics.iter().any(|p| same(p) && p.at + 1 == self.here()) {
                // The last one can fall through.
                let at = self.here() - 1;
                self.panics.retain(|p| p.at != at);
                self.code.pop();
            }
            let tail = self.here();
            while i < self.panics.len() && same(&self.panics[i]) { let at = self.panics[i].at; patch(&mut self.code, at, tail); i += 1; }
            self.fn_line(f, func);
            self.branch_link(Target::Runtime(if bounds { Runtime::PanicBounds } else { Runtime::Panic }));
            if self.panics.is_empty() { break; }
        }
    }

    // ------------------------------------------------------------ Frame

    fn plan_frame(&mut self, f: &Func, is: &Isel, ra: &Ra, calls: bool) {
        self.pairs.clear();
        if calls { self.pairs.push((FP, LR)); }
        // An odd register, NONE being its partner, takes as much room as two.
        for (class, mut rest) in ra.callee_used.into_iter().enumerate() {
            let base = class as u32 * FLOAT;
            while rest != 0 {
                let a = rest.trailing_zeros();
                rest &= rest - 1;
                let b = if rest == 0 { NONE } else { base + rest.trailing_zeros() };
                rest &= rest.wrapping_sub(1);
                self.pairs.push((base + a, b));
            }
        }
        self.saved = self.pairs.len() as u32 * 16;
        // Small slots go first, where loads and stores reach them directly.
        let mut end = (self.out_words + ra.slots) as u64 * 8;
        self.slot_at.clear();
        self.slot_at.resize(f.slots.len(), 0);
        self.by_size.clear();
        self.by_size.extend((0..f.slots.len() as u32).filter(|&s| is.slot_used[s as usize]));
        self.by_size.sort_by_key(|&s| f.slots[s as usize].size);
        for &s in &self.by_size {
            let slot = f.slots[s as usize];
            end = end.next_multiple_of(slot.align as u64);
            self.slot_at[s as usize] = end;
            end += slot.size as u64;
        }
        self.body = end.next_multiple_of(16);
    }

    fn prologue(&mut self) {
        let saved = self.saved as i32;
        for k in 0..self.pairs.len() {
            let (a, b) = self.pairs[k];
            let at = 16 * k as i32;
            self.push(match (a >= FLOAT, b) {
                // An odd x register shares its pair with the zero register.
                (false, b) => { let b = if b == NONE { ZR } else { b }; if k == 0 { stp_pre(a, b, SP, -saved) } else { stp(a, b, SP, at) } }
                (true, NONE) => if k == 0 { str_d_pre(a - FLOAT, SP, -saved) } else { mem_op(3, true, 0) | 0x3900_0000 | (at as u32 / 8) << 10 | SP << 5 | a - FLOAT },
                (true, b) => if k == 0 { stp_d_pre(a - FLOAT, b - FLOAT, SP, -saved) } else { stp_d(a - FLOAT, b - FLOAT, SP, at) },
            });
            if a == FP { self.push(add_imm(true, FP, SP, 0)); }
        }
        // Touch every page of a big frame in order, so that running out of
        // stack always hits the guard page. The caller may have left some of
        // its own frame untouched, so begin with its last word.
        let page = if self.linux { 4096 } else { PAGE };
        let untouched = if self.linux { 1024 } else { UNTOUCHED };
        if self.saved == 0 && self.body > untouched { self.push(ldr_x(ZR, SP, 0)); }
        let pages = self.body / page;
        let page_imm = arith_imm(page).unwrap();
        if pages > 4 {
            mov_imm(&mut self.code, X16, pages);
            self.code.extend([
                sub_imm(true, SP, SP, page_imm), str_x(ZR, SP, 0), subs_imm(true, X16, X16, 1),
                b_cond(NE) | (-3i32 as u32 & 0x7FFFF) << 5,
            ]);
        } else {
            for _ in 0..pages { self.code.extend([sub_imm(true, SP, SP, page_imm), str_x(ZR, SP, 0)]); }
        }
        self.move_sp(self.body % page, false);
        if self.body % page > untouched { self.push(str_x(ZR, SP, 0)); }
        self.note(Ev::Kill(X16));
    }

    fn epilogue(&mut self) {
        if self.epilogue_at != NONE {
            let at = self.here();
            self.push(B);
            patch(&mut self.code, at, self.epilogue_at);
            return;
        }
        let start = self.here();
        self.move_sp(self.body, true);
        let saved = self.saved as i32;
        for k in (0..self.pairs.len()).rev() {
            let (a, b) = self.pairs[k];
            let at = 16 * k as i32;
            self.push(match (a >= FLOAT, b) {
                (false, b) => { let b = if b == NONE { ZR } else { b }; if k == 0 { ldp_post(a, b, SP, saved) } else { ldp(a, b, SP, at) } }
                (true, NONE) => if k == 0 { ldr_d_post(a - FLOAT, SP, saved) } else { mem_op(3, true, 1) | 0x3900_0000 | (at as u32 / 8) << 10 | SP << 5 | a - FLOAT },
                (true, b) => if k == 0 { ldp_d_post(a - FLOAT, b - FLOAT, SP, saved) } else { ldp_d(a - FLOAT, b - FLOAT, SP, at) },
            });
        }
        self.push(RET);
        // Worth sharing if it is long.
        if self.here() - start > 3 { self.epilogue_at = start; }
    }

    fn move_sp(&mut self, bytes: u64, up: bool) {
        let op = if up { add_imm } else { sub_imm };
        if bytes >= 1 << 24 {
            mov_imm(&mut self.code, X16, bytes);
            self.push(if up { add_sp } else { sub_sp }(X16));
            return;
        }
        let bytes = bytes as u32;
        if bytes >> 12 != 0 { self.push(op(true, SP, SP, bytes >> 12 | 1 << 12)); }
        if bytes & 0xFFF != 0 { self.push(op(true, SP, SP, bytes & 0xFFF)); }
    }
}

/// The block at whose start the frame can be set up so that all blocks for
/// which `needs` holds have it: it dominates them, is in no loop, and what it
/// reaches is only reached through it.
pub fn frame_block(cfg: &Cfg, needs: impl Fn(u32) -> bool) -> Option<u32> {
    let mut s = NONE;
    for &b in &cfg.order { if needs(b) { s = if s == NONE { b } else { cfg.common_dom(s, b) }; } }
    if s == NONE { return None; }
    // Each attempt looks at all blocks, so make only a few.
    for _ in 0..4 {
        while cfg.blocks[s as usize].depth != 0 { s = cfg.blocks[s as usize].idom; }
        if s == 0 { return Some(0); }
        let closed = cfg.order.iter().all(|&b| !cfg.dominates(s, b) || cfg.succs(b).iter().all(|&t| cfg.dominates(s, t)));
        if closed { return Some(s); }
        s = cfg.blocks[s as usize].idom;
    }
    Some(0)
}

fn invert(word: u32) -> u32 { if word >> 24 == 0x54 { word ^ 1 } else { word ^ 1 << 24 } }

/// Points the branch at index `at` to index `to`; false if it cannot reach.
fn patch(code: &mut [u32], at: u32, to: u32) -> bool {
    let word = &mut code[at as usize];
    let delta = to as i32 - at as i32;
    if *word >> 26 == B >> 26 {
        *word = B | delta as u32 & 0x03FF_FFFF;
        (-(1 << 25)..1 << 25).contains(&delta)
    } else if *word & 0x7E00_0000 == 0x3600_0000 {
        *word = *word & 0xFFF8_001F | (delta as u32 & 0x3FFF) << 5;
        (-(1 << 13)..1 << 13).contains(&delta)
    } else {
        *word = *word & 0xFF00_001F | (delta as u32 & 0x7FFFF) << 5;
        (-(1 << 18)..1 << 18).contains(&delta)
    }
}
