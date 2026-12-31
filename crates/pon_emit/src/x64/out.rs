//! x86-64 (System V AMD64) code emission from register-allocated `Isel` + `Ra`.
//!
//! Reuses `pon_codegen::x64::enc` and `pon_codegen::x64::atomic` directly.
//! Follows the exact same ABI, stack-probe, panic, and frame-pointer conventions as
//! `pon_codegen::x64::{gen, runtime}` so debug and release functions mix freely.
use crate::cfg::{Cfg, End};
use crate::check::{Ev, Trace};
use crate::homes::Homes;
use crate::isel::{Con, FLOAT, Isel, K, Mi, Place, STORES, T_BOUNDS, Trap};
use crate::ra::{AT_START, BEFORE, Loc, Move, REMAT, Ra, SLOT};
use crate::table::{Edge, Tables};
use crate::x64::{INT_ARG_REGS, MemAt, PARAM_STACK, PacketAddr, XOp};
use crate::NONE;
use pon_codegen::x64::atomic;
use pon_codegen::x64::enc::*;
use pon_ir::*;
use pon_ssa::{Func, Lane};

const SCRATCH_G0: u8 = R10;
const SCRATCH_G1: u8 = R11;
const SCRATCH_X0: u8 = XMM14;
const SCRATCH_X1: u8 = XMM15;
// Vector scratch XMM registers (reserved by `ra` when `is.expressions` is true).
const V_TMP: u8 = XMM7;
const V_ACC: u8 = XMM8;
const V_REUSE: u8 = XMM9;
const V_SB: u8 = XMM10;
const V_SC: u8 = XMM11;
const V_STK: [u8; 4] = [XMM12, XMM13, XMM14, XMM15];
const PROBE_PAGE: i32 = 4096;
const MAX_FRAME: u64 = 1 << 30;

struct Fix {
    at: usize,
    to: u32,
}

struct Side {
    at: usize,
    at2: usize,
    b: u32,
    k: usize,
}

#[derive(Clone, Copy)]
enum BrCond {
    Single(Cc),
    FpEq,
    FpNe,
}

#[inline]
fn is_spill(l: Loc) -> bool {
    l >= SLOT && l != REMAT
}

fn cc_for(op: CmpOp, signed: bool) -> Cc {
    match (op, signed) {
        (CmpOp::Eq, _) => Cc::E,
        (CmpOp::Ne, _) => Cc::NE,
        (CmpOp::Lt, true) => Cc::L,
        (CmpOp::Le, true) => Cc::LE,
        (CmpOp::Gt, true) => Cc::G,
        (CmpOp::Ge, true) => Cc::GE,
        (CmpOp::Lt, false) => Cc::B,
        (CmpOp::Le, false) => Cc::BE,
        (CmpOp::Gt, false) => Cc::A,
        (CmpOp::Ge, false) => Cc::AE,
    }
}

struct Stub {
    at: usize,
    trap: u32,
    args: [(Loc, Con); 2],
}

const NOTHING: (Loc, Con) = (REMAT, Con::Num(0));

#[derive(Clone, Copy)]
struct Tail {
    at: usize,
    func: SymId,
    bounds: bool,
}

#[derive(Default)]
pub struct X64Out {
    pub linux: bool,
    code: Vec<u8>,
    relocs: Vec<Reloc>,
    callers: Vec<Caller>,
    strs: Vec<Vec<u8>>,
    str_of: Vec<u32>,
    fixes: Vec<Fix>,
    sides: Vec<Side>,
    stubs: Vec<Stub>,
    /// Divisions of 64 bits whose operands need them: (jump to it, where it goes on, divisor, signed).
    divisions: Vec<(usize, usize, u8, bool)>,
    labels: Vec<usize>,
    fwd: Vec<u32>,
    edge_at: Vec<(u32, u32)>,
    tables: Tables,
    /// Where the address of a table is, and which one.
    table_at: Vec<(usize, u32)>,
    /// Per edge, if there is a table: where its moves are, 0 if they are still to come, or NONE.
    table_sides: Vec<u32>,
    panics: Vec<Tail>,

    // Frame layout (all offsets negative from rbp)
    framed: bool,
    callee_regs: Vec<u8>,
    saved_bytes: i32,
    spill_base: i32, // rbp - spill_base - 8 * (slot + 1)
    /// Places of 16 bytes among them, and by how many words they are moved to be at multiples of 16.
    wide_slots: (u32, u32),
    /// The first number of a `Home`, and for each its distance from RBP and whether it has 16 bytes.
    first_home: u32,
    homes: Vec<(i32, bool)>,
    wide_by: i32,
    call_at_off: i32,
    slot_offs: Vec<i32>,
    out_arg_space: i32,
    sub_rsp: i32,

    // Parallel move resolver
    pend: Vec<Move>,
    readers: Vec<u32>,
    writer: Vec<u32>,
    ready: Vec<u32>,

    pub trace: Option<Trace>,
    /// The scratch registers that hold an operand of the instruction in work (general ones in bits
    /// 0 to 15, `xmm` in 16 to 31). Only the debug assertions look at it: the allocator and its check
    /// do not know these registers, so a second use would silently destroy the first.
    held: u32,
}

impl X64Out {
    pub fn run(&mut self, f: &Func, cfg: &Cfg, is: &Isel, ra: &Ra) -> CompiledFn {
        self.code.clear();
        self.relocs.clear();
        self.callers.clear();
        self.strs.clear();
        self.str_of.clear();
        self.str_of.resize(f.strs.len(), NONE);
        self.fixes.clear();
        self.sides.clear();
        self.stubs.clear();
        self.divisions.clear();
        self.panics.clear();
        self.table_at.clear();
        self.table_sides.clear();
        self.labels.clear();
        self.labels.resize(cfg.blocks.len(), usize::MAX);
        self.pend.clear();
        self.readers.clear();
        let places = SLOT as usize + ra.slots as usize + ra.homes.len();
        self.readers.resize(places, 0);
        self.writer.clear();
        self.writer.resize(places, NONE);
        if let Some(t) = &mut self.trace {
            t.clear();
        }

        // Index edge moves by key `b * 2 + k`.
        self.edge_at.clear();
        self.edge_at.resize(cfg.blocks.len() * 2, (0, 0));
        let mut ei = 0;
        while ei < ra.edge_moves.len() {
            let mut ej = ei;
            while ej < ra.edge_moves.len() && ra.edge_moves[ej].key == ra.edge_moves[ei].key {
                ej += 1;
            }
            self.edge_at[ra.edge_moves[ei].key as usize] = (ei as u32, ej as u32);
            ei = ej;
        }

        self.plan_frame(f, is, ra);
        self.forward(cfg, is, ra);
        let edges = &self.edge_at;
        self.tables.find(cfg, is, ra, None, false, |(b, k)| edges[b as usize * 2 + k]);

        if self.framed {
            self.prologue();
        }

        // Entry block parameters.
        if let Some(t) = &mut self.trace {
            t.block(0);
            for &(p, r) in &is.params {
                if p != NONE && r < SLOT {
                    t.push(Ev::Def(p, r));
                }
            }
        }
        // First handle register parameters in parallel.
        for &(p, src) in &is.params {
            if p == NONE || src >= SLOT {
                continue;
            }
            let dst = ra.at(p, 0);
            if dst != NONE {
                self.pend.push(Move { key: 0, src, dst, c: Con::Num(0) });
            }
        }
        self.moves();
        // Then load any 7th+ incoming integer parameters from `[rbp + 16 + k * 8]`.
        for &(p, src) in &is.params {
            if p == NONE || src < PARAM_STACK {
                continue;
            }
            let dst = ra.at(p, 0);
            if dst == NONE {
                continue;
            }
            let k = (src & !PARAM_STACK) as i32;
            let mem = Mem::base(RBP, 16 + k * 8);
            if dst < SLOT {
                mov_rm(&mut self.code, true, dst as u8, mem);
                self.note(Ev::Def(p, dst));
            } else {
                mov_rm(&mut self.code, true, SCRATCH_G1, mem);
                self.note(Ev::Def(p, SCRATCH_G1 as Loc));
                self.mv(dst, SCRATCH_G1 as Loc, Con::Num(0));
            }
        }

        // Emit blocks in layout order.
        let mut m = 0usize;
        let mut flushed = false;
        // The innermost loops that have not begun yet: they start at a multiple of 32, so that a short one
        // lies in one line of the caches for code and decoded instructions. Next to a call that is nothing.
        let mut inner = vec![true; cfg.loops.len()];
        for l in &cfg.loops {
            if l.parent != NONE {
                inner[l.parent as usize] = false;
            }
        }
        for &b in &cfg.order {
            let (x, s) = (&cfg.blocks[b as usize], is.spans[b as usize]);
            if x.lp != NONE && !x.cold && is.code[s.start as usize..s.end as usize].iter().any(|m| matches!(m.k, K::Call | K::Print)) {
                inner[x.lp as usize] = false;
            }
        }
        for (n, &b) in cfg.order.iter().enumerate() {
            let x = &cfg.blocks[b as usize];
            if x.cold && !flushed {
                flushed = true;
                self.side_blocks(cfg, ra);
            }
            if b != 0 {
                if let Some(t) = &mut self.trace {
                    t.block(b);
                }
            }
            let sunk = match *cfg.preds(b) {
                [p] if cfg.succs(p).len() == 2 => Some((p, (cfg.blocks[p as usize].succ[1] == b) as u32)),
                _ => None,
            };
            if self.tables.gone[b as usize] {
                for k in 0..2 { self.table_edge(cfg, (b, k)); }
                continue;
            }
            if self.fwd[b as usize] != b {
                if let Some((p, k)) = sunk {
                    self.note(Ev::Rename(p, k));
                }
                self.to_edge(x.succ[0], Some((b, 0)));
                continue;
            }
            let next = cfg.order[n + 1..]
                .iter()
                .copied()
                .find(|&c| self.fwd[c as usize] == c && !self.tables.gone[c as usize])
                .filter(|&c| flushed || !cfg.blocks[c as usize].cold)
                .unwrap_or(NONE);
            if x.lp != NONE && !x.cold && std::mem::take(&mut inner[x.lp as usize]) {
                align(&mut self.code, 32);
            }
            self.labels[b as usize] = self.here();
            if let Some((p, k)) = sunk {
                self.edge(ra, p, k as usize);
                self.note(Ev::Rename(p, k));
            }
            let s = is.spans[b as usize];
            for i in s.start..s.end {
                if m < ra.moves.len() && ra.moves[m].key < (i + 1) * 2 {
                    for phase in [AT_START, BEFORE] {
                        while m < ra.moves.len() && ra.moves[m].key == i * 2 + phase {
                            self.pend.push(ra.moves[m]);
                            m += 1;
                        }
                        if !self.pend.is_empty() {
                            self.moves();
                        }
                    }
                }
                let mi = &is.code[i as usize];
                self.held = 0;
                let table = self.tables.at[b as usize];
                if table != NONE {
                    if mi.k == K::Branch { self.table_jump(cfg, is, ra, b, i); continue; }
                    if i >= self.tables.list[table as usize].cut { continue; }
                }
                match mi.k {
                    K::Op => self.emit_op(is, ra, mi, i),
                    K::Slot => self.emit_slot(is, ra, mi, i),
                    K::Packet => self.emit_packet(f, is, ra, mi, i),
                    K::Copy => self.emit_copy(is, ra, mi, i),
                    K::Const => {
                        let loc = ra.at(mi.d, i * 2 + 1);
                        if loc < SLOT {
                            self.make(loc, is.vregs[mi.d as usize].con);
                            self.note(Ev::Def(mi.d, loc));
                        }
                    }
                    K::Bounds => self.emit_bounds(is, ra, mi, i),
                    K::Call => self.emit_call(f, is, ra, mi, i),
                    K::Print => self.emit_print(is, ra, mi, i),
                    K::Frame | K::Trap => {}
                    K::Jump => {
                        self.edge(ra, b, 0);
                        self.to_edge(x.succ[0], Some((b, 0)));
                        self.jump(x.succ[0], next);
                    }
                    K::Branch => self.emit_branch(cfg, is, ra, mi, i, b, next),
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
                        self.epilogue();
                    }
                    K::Panic => {
                        let Trap { kind, loc, .. } = is.traps[mi.n as usize];
                        let text = self.str_from_func(kind);
                        self.addr(RDI, text);
                        self.panic_at(loc.pos, loc.func, false);
                    }
                    K::Brk => ud2(&mut self.code),
                }
                if self.trace.is_some() && !ra.homes.is_empty() { self.changed(is, ra, i) }
            }
        }

        self.side_blocks(cfg, ra);
        for (at, back, by, signed) in std::mem::take(&mut self.divisions) {
            let here = self.here();
            patch_rel32(&mut self.code, at, here);
            if signed {
                cqo(&mut self.code);
                idiv(&mut self.code, true, by);
            } else {
                alu_rr(&mut self.code, Alu::Xor, false, RDX, RDX);
                div(&mut self.code, true, by);
            }
            let end = jmp_rel32(&mut self.code, 0);
            patch_rel32(&mut self.code, end, back);
        }
        self.trap_stubs(f, is);

        // Patch all block jumps.
        for Fix { at, to } in std::mem::take(&mut self.fixes) {
            let dst = self.labels[self.fwd[to as usize] as usize];
            debug_assert!(dst != usize::MAX);
            patch_rel32(&mut self.code, at, dst);
        }

        for (at, n) in std::mem::take(&mut self.table_at) {
            let (sides, labels, fwd) = (&self.table_sides, &self.labels, &self.fwd);
            let to = self.tables.list[n as usize].plan.to.iter().map(|e| match sides[e.0 as usize * 2 + e.1] {
                NONE => labels[fwd[cfg.blocks[e.0 as usize].succ[e.1] as usize] as usize],
                at => at as usize,
            });
            table_words(&mut self.code, at, to);
        }

        for (n, &at) in self.str_of.iter().enumerate() {
            if at != NONE {
                self.strs[at as usize] = f.strs[n].as_bytes().to_vec();
            }
        }

        CompiledFn {
            frames: vec![],
            callers: std::mem::take(&mut self.callers),
            unwind: vec![],
            code: Code::X64(std::mem::take(&mut self.code)),
            relocs: std::mem::take(&mut self.relocs),
            strs: std::mem::take(&mut self.strs),
            tables: f.tables.clone(),
        }
    }

    #[inline]
    fn here(&self) -> usize { self.code.len() }
    #[inline]
    fn note(&mut self, e: Ev) { if let Some(t) = &mut self.trace { t.push(e); } }
    #[inline]
    fn to_edge(&mut self, to: u32, rename: Option<(u32, u32)>) { self.note(Ev::Edge(to, rename)); }

    fn call_target(&mut self, target: Target) {
        let at = call_rel32(&mut self.code, 0);
        self.relocs.push(Reloc { at: at as u32, kind: RelocKind::Disp32, target });
    }

    fn addr(&mut self, dst: u8, target: Target) {
        lea(&mut self.code, true, dst, Mem::rip(0));
        let at = self.here() - 4;
        self.relocs.push(Reloc { at: at as u32, kind: RelocKind::RipRel32, target });
    }

    fn str_from_func(&mut self, n: u32) -> Target {
        if self.str_of[n as usize] == NONE {
            self.str_of[n as usize] = self.strs.len() as u32;
            self.strs.push(vec![]);
        }
        Target::Str(self.str_of[n as usize])
    }

    fn string(&mut self, s: &[u8]) -> Target {
        let n = self.strs.len();
        for k in n.saturating_sub(4)..n {
            if self.strs[k] == s {
                return Target::Str(k as u32);
            }
        }
        self.strs.push(s.to_vec());
        Target::Str(n as u32)
    }

    /// For the check: homes that instruction `i` writes to lose their values.
    fn changed(&mut self, is: &Isel, ra: &Ra, i: u32) {
        let m = &is.code[i as usize];
        let mut kept = if m.k == K::Slot && m.fl & STORES != 0 && m.c != NONE { ra.home_of(m.c) } else { NONE };
        if kept != NONE && self.spill_mem(kept) != Mem::base(RBP, self.place_off(is.places[m.n as usize])) { kept = NONE }
        let mut lost = vec![];
        Homes::changed(is, &ra.homes, i, |n| lost.push(self.first_home + n as u32));
        for l in lost { if l != kept { self.note(Ev::Kill(l)) } }
    }

    // ------------------------------------------------------------ Frame

    fn plan_frame(&mut self, f: &Func, is: &Isel, ra: &Ra) {
        self.callee_regs.clear();
        let mut mask = ra.callee_used[0];
        while mask != 0 {
            let r = mask.trailing_zeros() as u8;
            mask &= mask - 1;
            self.callee_regs.push(r);
        }
        self.saved_bytes = (self.callee_regs.len() as i32) * 8;

        let has_calls = !ra.calls.is_empty();
        let has_call_at = is.calls.iter().any(|c| c.target.is_none() && c.more == 0);
        let has_prints = !is.prints.is_empty();
        let has_stack_params = is.params.iter().any(|&(p, r)| p != NONE && r >= PARAM_STACK);
        let has_caller_pos = is.traps.iter().any(|t| t.loc.pos == Pos::CALLER);
        let any_slot = is.slot_used.contains(&true);

        let mut max_out = 0i32;
        for c in &is.calls {
            let mut ni = 0usize;
            c.args_for(true, &is.pool, |a, _| {
                if !a.float {
                    ni += 1;
                }
            });
            let is_call_at = c.target.is_none() && c.more == 0;
            let call_ints = if is_call_at { ni.saturating_sub(1) } else { ni };
            if call_ints > 6 {
                max_out = max_out.max(((call_ints - 6) * 8) as i32);
            }
        }
        if has_prints {
            // Up to 8 print args (5 in regs, 3 on stack -> 24 bytes).
            max_out = max_out.max(32);
        }
        self.out_arg_space = (max_out as usize).next_multiple_of(16) as i32;

        self.framed = !self.callee_regs.is_empty()
            || ra.slots > 0
            || any_slot
            || has_calls
            || has_prints
            || has_stack_params
            || has_caller_pos
            || cleanup();

        self.spill_base = self.saved_bytes;
        self.wide_slots = ra.wide_slots;
        self.wide_by = (self.spill_base / 8 + ra.wide_slots.0 as i32) % 2;
        let mut off = -(self.saved_bytes + (ra.slots as i32) * 8);

        if has_call_at {
            off -= 8;
            self.call_at_off = off;
        } else {
            self.call_at_off = 0;
        }

        self.slot_offs.clear();
        self.slot_offs.resize(f.slots.len(), 0);
        for (s, slot) in f.slots.iter().enumerate() {
            if !is.slot_used[s] {
                continue;
            }
            // Align arrays/buffers >= 16 bytes to 16 bytes so SSE2 vector loads/stores
            // never split 64-byte cache lines on hot loops (e.g. addrows, threshold).
            let align = (slot.align as i32).max(if slot.size >= 16 { 16 } else { 1 });
            off -= slot.size as i32;
            let rem = (-off) % align;
            if rem != 0 {
                off -= align - rem;
            }
            self.slot_offs[s] = off;
        }
        self.first_home = SLOT + ra.slots;
        self.homes.clear();
        for h in &ra.homes { self.homes.push((self.place_off(Place { slot: h.slot, off: h.off }), h.wide)) }

        if self.framed {
            let total_below_rbp = (-off).max(self.saved_bytes) + self.out_arg_space;
            let aligned_below_rbp = (total_below_rbp as u64).next_multiple_of(16).min(MAX_FRAME) as i32;
            self.sub_rsp = aligned_below_rbp - self.saved_bytes;
        } else {
            self.sub_rsp = 0;
        }
    }

    fn prologue(&mut self) {
        push(&mut self.code, RBP);
        mov_rr(&mut self.code, true, RBP, RSP);
        for &r in &self.callee_regs {
            push(&mut self.code, r);
        }
        let sub_rsp = self.sub_rsp;
        if sub_rsp <= 0 {
            return;
        }
        // Less than a page: with a full page the next call's return address could land behind the guard page.
        if sub_rsp < PROBE_PAGE {
            alu_ri(&mut self.code, Alu::Sub, true, RSP, sub_rsp);
            return;
        }
        if sub_rsp <= 4 * PROBE_PAGE {
            // Unroll 1..4 page probes inline with zero branches (helps hot recursive frames).
            let mut rem = sub_rsp;
            while rem > PROBE_PAGE {
                alu_ri(&mut self.code, Alu::Sub, true, RSP, PROBE_PAGE);
                mov_mi8(&mut self.code, Mem::base(RSP, 0), 0);
                rem -= PROBE_PAGE;
            }
            alu_ri(&mut self.code, Alu::Sub, true, RSP, rem);
            mov_mi8(&mut self.code, Mem::base(RSP, 0), 0);
            return;
        }
        // Touch every 4 KB page top-down so stack overflow always hits the guard page.
        mov_rr(&mut self.code, true, R11, RSP);
        alu_ri(&mut self.code, Alu::Sub, true, R11, sub_rsp);
        let probe = self.here();
        alu_ri(&mut self.code, Alu::Sub, true, RSP, PROBE_PAGE);
        alu_rr(&mut self.code, Alu::Cmp, true, RSP, R11);
        let done = jcc_rel32(&mut self.code, Cc::BE, 0);
        mov_mi8(&mut self.code, Mem::base(RSP, 0), 0);
        let back = jmp_rel32(&mut self.code, 0);
        patch_rel32(&mut self.code, back, probe);
        let done_at = self.here();
        patch_rel32(&mut self.code, done, done_at);
        mov_rr(&mut self.code, true, RSP, R11);
        mov_mi8(&mut self.code, Mem::base(RSP, 0), 0);
    }

    fn epilogue(&mut self) {
        if self.framed {
            if self.sub_rsp > 0 {
                alu_ri(&mut self.code, Alu::Add, true, RSP, self.sub_rsp);
            }
            for &r in self.callee_regs.iter().rev() {
                pop(&mut self.code, r);
            }
            pop(&mut self.code, RBP);
        }
        ret(&mut self.code);
    }

    #[inline]
    fn spill_mem(&self, slot: Loc) -> Mem {
        if slot >= self.first_home { return Mem::base(RBP, self.homes[(slot - self.first_home) as usize].0) }
        let mut k = (slot - SLOT) as i32;
        // The lower address is that of the second word.
        if self.is_wide(slot) { k += 1 + self.wide_by; }
        Mem::base(RBP, -(self.spill_base + (k + 1) * 8))
    }

    #[inline]
    fn is_wide(&self, slot: Loc) -> bool {
        if slot >= self.first_home { return self.homes[(slot - self.first_home) as usize].1 }
        (self.wide_slots.0..self.wide_slots.1).contains(&(slot - SLOT))
    }

    #[inline]
    fn place_off(&self, p: Place) -> i32 {
        (self.slot_offs[p.slot as usize] as i64 + p.off) as i32
    }

    // ------------------------------------------------------------ Control flow

    fn forward(&mut self, cfg: &Cfg, is: &Isel, ra: &Ra) {
        self.fwd.clear();
        self.fwd.extend(0..cfg.blocks.len() as u32);
        for &b in cfg.rpo.iter().rev() {
            let s = is.spans[b as usize];
            let x = &cfg.blocks[b as usize];
            if b == 0 || x.end != End::Jump || s.end - s.start != 1 {
                continue;
            }
            let (from, to) = self.edge_at[b as usize * 2];
            if from != to {
                continue;
            }
            if let &[p] = cfg.preds(b) && cfg.succs(p).len() == 2 {
                let k = (cfg.blocks[p as usize].succ[1] == b) as usize;
                let (from, to) = self.edge_at[p as usize * 2 + k];
                if from != to {
                    continue;
                }
            }
            let i = ra.moves.partition_point(|m| m.key < s.start * 2);
            if ra.moves.get(i).is_some_and(|m| m.key < s.end * 2) {
                continue;
            }
            let to = self.fwd[x.succ[0] as usize];
            if to != b {
                self.fwd[b as usize] = to;
            }
        }
        for b in 0..self.fwd.len() {
            let mut t = self.fwd[b];
            let mut steps = 0;
            while self.fwd[t as usize] != t && steps < 64 {
                t = self.fwd[t as usize];
                steps += 1;
            }
            if self.fwd[t as usize] == t && t != b as u32 {
                self.fwd[b] = t;
            } else if self.fwd[t as usize] != t {
                self.fwd[b] = b as u32;
            }
        }
    }

    fn edge(&mut self, ra: &Ra, b: u32, k: usize) {
        let (from, to) = self.edge_at[b as usize * 2 + k];
        self.pend.extend_from_slice(&ra.edge_moves[from as usize..to as usize]);
        self.moves();
    }

    fn jump(&mut self, to: u32, next: u32) {
        if self.fwd[to as usize] == next {
            return;
        }
        let at = jmp_rel32(&mut self.code, 0);
        self.fixes.push(Fix { at, to });
    }

    fn emit_br_cond(&mut self, cond: BrCond, k: usize) -> (usize, usize) {
        match (cond, k) {
            (BrCond::Single(cc), 0) => (jcc_rel32(&mut self.code, cc, 0), usize::MAX),
            (BrCond::Single(cc), _) => (jcc_rel32(&mut self.code, cc.invert(), 0), usize::MAX),
            (BrCond::FpEq, 0) | (BrCond::FpNe, 1) => {
                // Jump iff ordered and equal (`PF=0 && ZF=1`).
                let jp = jcc_rel32(&mut self.code, Cc::P, 0);
                let je = jcc_rel32(&mut self.code, Cc::E, 0);
                let skip = self.here();
                patch_rel32(&mut self.code, jp, skip);
                (je, usize::MAX)
            }
            (BrCond::FpEq, _) | (BrCond::FpNe, _) => {
                // Jump iff unordered or not equal (`PF=1 || ZF=0`).
                let jp = jcc_rel32(&mut self.code, Cc::P, 0);
                let jne = jcc_rel32(&mut self.code, Cc::NE, 0);
                (jp, jne)
            }
        }
    }

    fn emit_branch(&mut self, cfg: &Cfg, is: &Isel, ra: &Ra, mi: &Mi, i: u32, b: u32, next: u32) {
        let x = &cfg.blocks[b as usize];
        let has_moves = |s: &X64Out, k: usize| {
            s.edge_at[b as usize * 2 + k].0 != s.edge_at[b as usize * 2 + k].1
                && cfg.preds(x.succ[k]).len() > 1
        };
        let has = [has_moves(self, 0), has_moves(self, 1)];
        let cond = if mi.enc == NONE {
            let r = self.read_gpr(is, ra, mi.a, i, SCRATCH_G0);
            test8_rr(&mut self.code, r, r);
            BrCond::Single(Cc::NE)
        } else {
            match is.x64_ops[mi.enc as usize] {
                XOp::BranchCmp { op, ty } => {
                    let ra_r = self.read_gpr(is, ra, mi.a, i, SCRATCH_G0);
                    let bl = ra.at(mi.b, i * 2);
                    if is_spill(bl) {
                        self.note(Ev::Use(mi.b, bl));
                        let sm = self.spill_mem(bl);
                        self.cmp_rm(ty, ra_r, sm);
                    } else {
                        let rb_r = self.read_gpr(is, ra, mi.b, i, SCRATCH_G1);
                        self.cmp_rr(ty, ra_r, rb_r);
                    }
                    BrCond::Single(cc_for(op, ty.is_signed()))
                }
                XOp::BranchCmpImm { op, ty, imm } => {
                    let al = ra.at(mi.a, i * 2);
                    BrCond::Single(if is_spill(al) {
                        self.note(Ev::Use(mi.a, al));
                        let sm = self.spill_mem(al);
                        self.cmp_mi(ty, sm, imm);
                        cc_for(op, ty.is_signed())
                    } else {
                        let ra_r = self.read_gpr(is, ra, mi.a, i, SCRATCH_G0);
                        self.cmp_ri(op, ty, ra_r, imm)
                    })
                }
                XOp::BranchTest { ty, imm, invert } => {
                    let ra_r = self.read_gpr(is, ra, mi.a, i, SCRATCH_G0);
                    test_ri(&mut self.code, ty.bits() == 64, ra_r, imm);
                    BrCond::Single(if invert { Cc::E } else { Cc::NE })
                }
                XOp::BranchAnd { invert } => {
                    let ra_r = self.read_gpr(is, ra, mi.a, i, SCRATCH_G0);
                    let rb_r = self.read_gpr(is, ra, mi.b, i, SCRATCH_G1);
                    test8_rr(&mut self.code, ra_r, rb_r);
                    BrCond::Single(if invert { Cc::E } else { Cc::NE })
                }
                XOp::BranchFpCmp { op, single } => {
                    match op {
                        CmpOp::Gt | CmpOp::Ge | CmpOp::Eq | CmpOp::Ne => {
                            let xa = self.read_xmm(is, ra, mi.a, i, SCRATCH_X0);
                            let bl = ra.at(mi.b, i * 2);
                            if is_spill(bl) {
                                self.note(Ev::Use(mi.b, bl));
                                let sm = self.spill_mem(bl);
                                if single { ucomiss_rm(&mut self.code, xa, sm); } else { ucomisd_rm(&mut self.code, xa, sm); }
                            } else {
                                let xb = self.read_xmm(is, ra, mi.b, i, SCRATCH_X1);
                                if single { ucomiss(&mut self.code, xa, xb); } else { ucomisd(&mut self.code, xa, xb); }
                            }
                            match op {
                                CmpOp::Gt => BrCond::Single(Cc::A),
                                CmpOp::Ge => BrCond::Single(Cc::AE),
                                CmpOp::Eq => BrCond::FpEq,
                                CmpOp::Ne => BrCond::FpNe,
                                _ => unreachable!(),
                            }
                        }
                        CmpOp::Lt | CmpOp::Le => {
                            let xb = self.read_xmm(is, ra, mi.b, i, SCRATCH_X0);
                            let al = ra.at(mi.a, i * 2);
                            if is_spill(al) {
                                self.note(Ev::Use(mi.a, al));
                                let sm = self.spill_mem(al);
                                if single { ucomiss_rm(&mut self.code, xb, sm); } else { ucomisd_rm(&mut self.code, xb, sm); }
                            } else {
                                let xa = self.read_xmm(is, ra, mi.a, i, SCRATCH_X1);
                                if single { ucomiss(&mut self.code, xb, xa); } else { ucomisd(&mut self.code, xb, xa); }
                            }
                            BrCond::Single(if op == CmpOp::Lt { Cc::A } else { Cc::AE })
                        }
                    }
                }
                XOp::BranchCmpMem { op, ty, at } => {
                    let mem = self.mem_at(is, ra, mi, i, at);
                    let r = self.read_gpr(is, ra, mi.a, i, SCRATCH_G1);
                    match ty.size() {
                        1 => alu8_rm(&mut self.code, Alu::Cmp, r, mem),
                        2 => alu16_rm(&mut self.code, Alu::Cmp, r, mem),
                        n => alu_rm(&mut self.code, Alu::Cmp, n == 8, r, mem),
                    }
                    BrCond::Single(cc_for(op, ty.is_signed()))
                }
                XOp::BranchCmpMemImm { op, ty, imm, at } => {
                    let mem = self.mem_at(is, ra, mi, i, at);
                    match ty.size() {
                        1 => alu8_mi(&mut self.code, Alu::Cmp, mem, imm as i8),
                        2 => alu16_mi8(&mut self.code, Alu::Cmp, mem, imm as i8),
                        n => alu_mi(&mut self.code, Alu::Cmp, n == 8, mem, imm),
                    }
                    BrCond::Single(cc_for(op, ty.is_signed()))
                }
                XOp::BranchFpCmpMem { op, single, at } => {
                    let mem = self.mem_at(is, ra, mi, i, at);
                    let x = self.read_xmm(is, ra, mi.a, i, SCRATCH_X0);
                    if single { ucomiss_rm(&mut self.code, x, mem); } else { ucomisd_rm(&mut self.code, x, mem); }
                    match op {
                        CmpOp::Gt => BrCond::Single(Cc::A),
                        CmpOp::Ge => BrCond::Single(Cc::AE),
                        CmpOp::Eq => BrCond::FpEq,
                        CmpOp::Ne => BrCond::FpNe,
                        _ => unreachable!(),
                    }
                }
                _ => unreachable!("unexpected XOp in K::Branch"),
            }
        };

        let lab = [self.fwd[x.succ[0] as usize], self.fwd[x.succ[1] as usize]];
        let sunk = |k: usize| cfg.preds(x.succ[k]).len() == 1;
        let rename = |k: usize| if sunk(k) { None } else { Some((b, k as u32)) };

        if !has[0] && !has[1] {
            for k in 0..2 {
                self.to_edge(x.succ[k], rename(k));
            }
            if lab[0] == lab[1] {
                self.jump(x.succ[0], next);
                return;
            }
            let freq = |k: usize| cfg.blocks[x.succ[k] as usize].freq;
            let k = if lab[0] == next {
                1
            } else if lab[1] == next {
                0
            } else {
                (freq(1) > freq(0)) as usize
            };
            let (at, at2) = self.emit_br_cond(cond, k);
            self.fixes.push(Fix { at, to: x.succ[k] });
            if at2 != usize::MAX {
                self.fixes.push(Fix { at: at2, to: x.succ[k] });
            }
            self.jump(x.succ[1 - k], next);
            return;
        }

        let freq = |k: usize| cfg.blocks[x.succ[k] as usize].freq;
        let hot = (freq(1) > freq(0)) as usize;
        let k = if has[0] && has[1] {
            hot
        } else {
            let m = has[1] as usize;
            if lab[m] == next || m == hot { m } else { 1 - m }
        };
        let o = 1 - k;
        let (at, at2) = self.emit_br_cond(cond, o);
        if has[o] {
            self.note(Ev::Side(b, o as u32));
            self.sides.push(Side { at, at2, b, k: o });
        } else {
            self.fixes.push(Fix { at, to: x.succ[o] });
            if at2 != usize::MAX {
                self.fixes.push(Fix { at: at2, to: x.succ[o] });
            }
            self.to_edge(x.succ[o], rename(o));
        }
        if has[k] {
            self.edge(ra, b, k);
        }
        self.to_edge(x.succ[k], rename(k));
        self.jump(x.succ[k], next);
    }

    /// Control may take this edge, from the end of a table's block or one that is gone.
    fn table_edge(&mut self, cfg: &Cfg, (b, k): Edge) {
        let to = cfg.blocks[b as usize].succ[k];
        if self.on_the_side(cfg, (b, k)) {
            self.table_side((b, k));
            self.note(Ev::Side(b, k as u32));
        } else {
            self.to_edge(to, (cfg.preds(to).len() > 1).then_some((b, k as u32)));
        }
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
        self.sides.push(Side { at: usize::MAX, at2: usize::MAX, b: e.0, k: e.1 });
    }

    /// Instead of the branch `i` at the end of `b`.
    fn table_jump(&mut self, cfg: &Cfg, is: &Isel, ra: &Ra, b: u32, i: u32) {
        let n = self.tables.at[b as usize];
        let t = &self.tables.list[n as usize];
        let (v, bits, from, last, other) = (t.v, t.bits, t.plan.from, t.plan.to.len() as i32 - 1, t.plan.other);
        let r = self.read_gpr(is, ra, v, i, SCRATCH_G0);
        let (at, table) = table_jump(&mut self.code, bits, r, from, last, SCRATCH_G0, SCRATCH_G1);
        if self.table_sides.is_empty() { self.table_sides.resize(cfg.blocks.len() * 2, NONE); }
        if self.on_the_side(cfg, other) {
            self.table_sides[other.0 as usize * 2 + other.1] = 0;
            self.sides.push(Side { at, at2: usize::MAX, b: other.0, k: other.1 });
        } else {
            self.fixes.push(Fix { at, to: cfg.blocks[other.0 as usize].succ[other.1] });
        }
        self.table_at.push((table, n));
        for j in 0..=last as usize {
            let to = &self.tables.list[n as usize].plan.to;
            let e = to[j];
            if (j == 0 || to[j - 1] != e) && self.on_the_side(cfg, e) {
                self.table_side(e);
            }
        }
        for k in 0..2 {
            self.table_edge(cfg, (b, k));
        }
    }

    fn side_blocks(&mut self, cfg: &Cfg, ra: &Ra) {
        for Side { at, at2, b, k } in std::mem::take(&mut self.sides) {
            let here = self.here();
            if let Some(at) = self.table_sides.get_mut(b as usize * 2 + k) { *at = here as u32; }
            if at != usize::MAX { patch_rel32(&mut self.code, at, here); }
            if at2 != usize::MAX {
                patch_rel32(&mut self.code, at2, here);
            }
            if let Some(t) = &mut self.trace {
                t.enter_side(b, k as u32);
            }
            self.edge(ra, b, k);
            let to = cfg.blocks[b as usize].succ[k];
            self.to_edge(to, Some((b, k as u32)));
            self.jump(to, NONE);
        }
    }

    // ------------------------------------------------------------ Moves

    /// An operand comes into the scratch register `l` (or a value passes through it).
    fn hold(&mut self, l: Loc, stays: bool) {
        let bit = 1 << (if l >= FLOAT { l - FLOAT + 16 } else { l });
        debug_assert!(self.held & bit == 0, "the scratch register {l} still holds another operand");
        if stays {
            self.held |= bit;
        }
    }

    fn make(&mut self, reg: Loc, c: Con) {
        if reg >= FLOAT {
            let x = (reg - FLOAT) as u8;
            match c {
                Con::Num(0) => pxor(&mut self.code, x, x),
                Con::Num(bits) => {
                    self.hold(SCRATCH_G1 as Loc, false);
                    mov_imm(&mut self.code, SCRATCH_G1, bits, false);
                    mov_xg(&mut self.code, true, x, SCRATCH_G1);
                }
                _ => unreachable!("non-numeric float constant"),
            }
            return;
        }
        let g = reg as u8;
        match c {
            Con::Num(v) => mov_imm(&mut self.code, g, v, false),
            Con::Slot(s, off) => {
                let d = self.place_off(Place { slot: s, off: off as i64 });
                lea(&mut self.code, true, g, Mem::base(RBP, d));
            }
            Con::Str(s) => {
                let t = self.str_from_func(s);
                self.addr(g, t);
            }
            Con::Table(n) => self.addr(g, Target::Table(n)),
            Con::Func(s) => self.addr(g, Target::Func(SymId(s))),
        }
    }

    fn mv(&mut self, dst: Loc, src: Loc, c: Con) {
        if dst >= self.first_home && self.trace.is_some() {
            let range = |h: &(i32, bool)| (h.0, h.0 + if h.1 { 16 } else { 8 });
            let (from, to) = range(&self.homes[(dst - self.first_home) as usize]);
            for n in 0..self.homes.len() {
                let (a, b) = range(&self.homes[n]);
                if a < to && from < b { self.note(Ev::Kill(self.first_home + n as u32)) }
            }
        }
        if dst >= SLOT && src >= SLOT { self.note(Ev::Kill(if self.is_wide(dst) { FLOAT + SCRATCH_X1 as Loc } else { SCRATCH_G1 as Loc })) }
        self.note(Ev::Move(dst, src, c));
        if dst >= SLOT && !self.is_wide(dst) { self.note(Ev::Narrow(dst)) }
        let is_fp = |l: Loc| (FLOAT..SLOT).contains(&l);
        if dst < SLOT {
            match src {
                REMAT => self.make(dst, c),
                s if s >= SLOT => {
                    let m = self.spill_mem(s);
                    if self.is_wide(s) {
                        movdqu_rm(&mut self.code, (dst - FLOAT) as u8, m);
                    } else if is_fp(dst) {
                        movsd_rm(&mut self.code, (dst - FLOAT) as u8, m);
                    } else {
                        mov_rm(&mut self.code, true, dst as u8, m);
                    }
                }
                s => match (is_fp(dst), is_fp(s)) {
                    (false, false) => mov_rr(&mut self.code, true, dst as u8, s as u8),
                    (true, true) => movaps_rr(&mut self.code, (dst - FLOAT) as u8, (s - FLOAT) as u8),
                    (true, false) => mov_xg(&mut self.code, true, (dst - FLOAT) as u8, s as u8),
                    (false, true) => mov_gx(&mut self.code, true, dst as u8, (s - FLOAT) as u8),
                },
            }
            return;
        }
        // Store to stack slot `dst`.
        let m = self.spill_mem(dst);
        if self.is_wide(dst) {
            let from = if src >= SLOT {
                self.hold(FLOAT + SCRATCH_X1 as Loc, false);
                let sm = self.spill_mem(src);
                movdqu_rm(&mut self.code, SCRATCH_X1, sm);
                SCRATCH_X1
            } else {
                (src - FLOAT) as u8
            };
            movdqu_mr(&mut self.code, m, from);
            return;
        }
        if src >= SLOT {
            self.hold(SCRATCH_G1 as Loc, false);
        }
        match src {
            REMAT => {
                self.make(SCRATCH_G1 as Loc, c);
                mov_mr(&mut self.code, true, m, SCRATCH_G1);
            }
            s if s >= SLOT => {
                let sm = self.spill_mem(s);
                mov_rm(&mut self.code, true, SCRATCH_G1, sm);
                mov_mr(&mut self.code, true, m, SCRATCH_G1);
            }
            s if is_fp(s) => movsd_mr(&mut self.code, m, (s - FLOAT) as u8),
            s => mov_mr(&mut self.code, true, m, s as u8),
        }
    }

    /// The moves in `pend`, all at once. They stand between instructions, or come before anything of a
    /// call is read.
    fn moves(&mut self) {
        self.held = 0;
        if self.pend.is_empty() {
            return;
        }
        self.pend.retain(|m| m.src != m.dst);
        for (i, m) in self.pend.iter().enumerate() {
            if m.src != REMAT {
                self.readers[m.src as usize] += 1;
            }
            debug_assert!(self.writer[m.dst as usize] == NONE, "two moves to {}", m.dst);
            self.writer[m.dst as usize] = i as u32;
        }
        self.ready.clear();
        for (i, m) in self.pend.iter().enumerate() {
            if self.readers[m.dst as usize] == 0 {
                self.ready.push(i as u32);
            }
        }
        let mut left = self.pend.len();
        let mut scan = 0;
        while left != 0 {
            while let Some(i) = self.ready.pop() {
                let m = self.pend[i as usize];
                self.mv(m.dst, m.src, m.c);
                self.writer[m.dst as usize] = NONE;
                left -= 1;
                if m.src == REMAT {
                    continue;
                }
                self.readers[m.src as usize] -= 1;
                let w = self.writer[m.src as usize];
                if self.readers[m.src as usize] == 0 && w != NONE {
                    self.ready.push(w);
                }
            }
            if left == 0 {
                break;
            }
            while self.writer[self.pend[scan].dst as usize] != scan as u32 {
                scan += 1;
            }
            let l = self.pend[scan].dst;
            let free = if (FLOAT..SLOT).contains(&l) || l >= SLOT && self.is_wide(l) {
                FLOAT + SCRATCH_X0 as Loc
            } else {
                SCRATCH_G0 as Loc
            };
            self.mv(free, l, Con::Num(0));
            for m in &mut self.pend {
                if m.src == l && self.writer[m.dst as usize] != NONE {
                    m.src = free;
                    self.readers[free as usize] += 1;
                    self.readers[l as usize] -= 1;
                }
            }
            self.ready.push(scan as u32);
        }
        self.pend.clear();
    }

    // ------------------------------------------------------------ Operand helpers

    fn read_gpr(&mut self, is: &Isel, ra: &Ra, v: u32, i: u32, scratch: u8) -> u8 {
        let l = ra.at(v, i * 2);
        let r = if l < SLOT {
            l as u8
        } else {
            self.mv(scratch as Loc, l, is.vregs[v as usize].con);
            self.hold(scratch as Loc, true);
            scratch
        };
        self.note(Ev::Use(v, r as Loc));
        r
    }

    fn read_xmm(&mut self, is: &Isel, ra: &Ra, v: u32, i: u32, scratch: u8) -> u8 {
        let l = ra.at(v, i * 2);
        let r = if l < SLOT {
            (l - FLOAT) as u8
        } else {
            self.mv(FLOAT + scratch as Loc, l, is.vregs[v as usize].con);
            self.hold(FLOAT + scratch as Loc, true);
            scratch
        };
        self.note(Ev::Use(v, FLOAT + r as Loc));
        r
    }

    /// The memory operand `at` of `m`, whose registers are `m.b` and `m.c`. It uses SCRATCH_G0 at most.
    fn mem_at(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32, at: MemAt) -> Mem {
        let (base, off) = if at.slot != NONE {
            (RBP, self.place_off(Place { slot: at.slot, off: at.off as i64 }))
        } else {
            (self.read_gpr(is, ra, m.b, i, SCRATCH_G0), at.off)
        };
        if m.c == NONE {
            return Mem::base(base, off);
        }
        if base != SCRATCH_G0 || ra.at(m.c, i * 2) < SLOT {
            let idx = self.read_gpr(is, ra, m.c, i, SCRATCH_G0);
            return Mem::index(base, idx, at.scale, off);
        }
        let idx = self.read_gpr(is, ra, m.c, i, SCRATCH_G1);
        lea(&mut self.code, true, SCRATCH_G0, Mem::index(base, idx, at.scale, off));
        self.held = 1 << SCRATCH_G0;
        Mem::base(SCRATCH_G0, 0)
    }

    fn target_gpr(&self, ra: &Ra, d: u32, i: u32) -> (Loc, u8) {
        if d == NONE {
            return (NONE, SCRATCH_G0);
        }
        let l = ra.at(d, i * 2 + 1);
        (l, if l < SLOT { l as u8 } else { SCRATCH_G0 })
    }

    fn finish_gpr(&mut self, d: u32, l: Loc, r: u8) {
        if d == NONE {
            return;
        }
        self.note(Ev::Def(d, r as Loc));
        if l >= SLOT {
            self.mv(l, r as Loc, Con::Num(0));
        }
    }

    fn target_xmm(&self, ra: &Ra, d: u32, i: u32) -> (Loc, u8) {
        if d == NONE {
            return (NONE, SCRATCH_X0);
        }
        let l = ra.at(d, i * 2 + 1);
        (l, if l < SLOT { (l - FLOAT) as u8 } else { SCRATCH_X0 })
    }

    fn finish_xmm(&mut self, d: u32, l: Loc, r: u8) {
        if d == NONE {
            return;
        }
        self.note(Ev::Def(d, FLOAT + r as Loc));
        if l >= SLOT {
            self.mv(l, FLOAT + r as Loc, Con::Num(0));
        }
    }

    fn extend_abi(&mut self, ty: Ty, reg: u8) {
        match ty {
            Ty::I8 => movsx_rr8(&mut self.code, false, reg, reg),
            Ty::I16 => movsx_rr16(&mut self.code, false, reg, reg),
            Ty::U8 | Ty::Bool => movzx_rr8(&mut self.code, reg, reg),
            Ty::U16 => movzx_rr16(&mut self.code, reg, reg),
            Ty::U32 => mov_rr(&mut self.code, false, reg, reg),
            _ => {}
        }
    }

    fn emit_trap_jcc(&mut self, cc: Cc, trap: u32) {
        let at = jcc_rel32(&mut self.code, cc, 0);
        self.stubs.push(Stub { at, trap, args: [NOTHING; 2] });
    }

    // ------------------------------------------------------------ Operations

    fn emit_op(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32) {
        let op = is.x64_ops[m.enc as usize];
        match op {
            XOp::BinMem { op: bin, ty, at, trap } => {
                let alu = match bin {
                    BinOp::Add => Alu::Add,
                    BinOp::Sub => Alu::Sub,
                    BinOp::And => Alu::And,
                    BinOp::Or => Alu::Or,
                    BinOp::Xor => Alu::Xor,
                    BinOp::Mul => Alu::Cmp, // not used
                    _ => unreachable!(),
                };
                let x = ty.bits() == 64;
                let mem = self.mem_at(is, ra, m, i, at);
                let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G1);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                // The address may need SCRATCH_G0, and the register of the result.
                let in_mem = |r: u8| match mem {
                    Mem::Base { base, .. } => base == r,
                    Mem::Index { base, index, .. } => base == r || index == r,
                    Mem::RipRel(_) => false,
                };
                let work = if dl >= SLOT || (rd != ra_r && in_mem(rd)) { SCRATCH_G1 } else { rd };
                if work != ra_r {
                    mov_rr(&mut self.code, x, work, ra_r);
                }
                if bin == BinOp::Mul {
                    imul_rm(&mut self.code, x, work, mem);
                } else {
                    alu_rm(&mut self.code, alu, x, work, mem);
                }
                if let Some(t) = trap {
                    self.emit_trap_jcc(if ty.is_signed() { Cc::O } else { Cc::B }, t);
                }
                if dl < SLOT && work != rd {
                    mov_rr(&mut self.code, x, rd, work);
                    self.finish_gpr(m.d, dl, rd);
                } else {
                    self.finish_gpr(m.d, dl, work);
                }
            }
            XOp::FpBinMem { op: bin, single, at } => {
                let fop = match bin {
                    BinOp::Add => FpOp::Add,
                    BinOp::Sub => FpOp::Sub,
                    BinOp::Mul => FpOp::Mul,
                    BinOp::Div => FpOp::Div,
                    _ => unreachable!(),
                };
                let mem = self.mem_at(is, ra, m, i, at);
                let xa = self.read_xmm(is, ra, m.a, i, SCRATCH_X0);
                let (dl, xd) = self.target_xmm(ra, m.d, i);
                if xd != xa {
                    movaps_rr(&mut self.code, xd, xa);
                }
                fp_rm(&mut self.code, fop, single, xd, mem);
                self.finish_xmm(m.d, dl, xd);
            }
            XOp::IntBin { op: bin, ty, trap } => {
                let alu = match bin {
                    BinOp::Add => Alu::Add,
                    BinOp::Sub => Alu::Sub,
                    BinOp::And => Alu::And,
                    BinOp::Or => Alu::Or,
                    BinOp::Xor => Alu::Xor,
                    _ => unreachable!(),
                };
                let comm = bin != BinOp::Sub;
                let bits = ty.bits();
                let x = bits == 64;
                let al = ra.at(m.a, i * 2);
                let bl = ra.at(m.b, i * 2);
                let (dl, rd) = self.target_gpr(ra, m.d, i);

                // 3-address non-trapping 32/64-bit Add via LEA when uncoalesced.
                if bin == BinOp::Add && trap.is_none() && bits >= 32 && al < SLOT && bl < SLOT {
                    let ra_r = al as u8;
                    let rb_r = bl as u8;
                    self.note(Ev::Use(m.a, al));
                    self.note(Ev::Use(m.b, bl));
                    if rd != ra_r && rd != rb_r {
                        lea(&mut self.code, x, rd, Mem::index(ra_r, rb_r, 0, 0));
                        self.finish_gpr(m.d, dl, rd);
                        return;
                    }
                    let rhs = if rd == rb_r { ra_r } else { rb_r };
                    alu_rr(&mut self.code, Alu::Add, x, rd, rhs);
                    self.finish_gpr(m.d, dl, rd);
                    return;
                }

                // Memory operand fast path for spilled RHS (or spilled LHS when commutative) on 32/64-bit.
                if bits >= 32 && is_spill(bl) {
                    let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                    self.note(Ev::Use(m.b, bl));
                    if rd != ra_r {
                        mov_rr(&mut self.code, x, rd, ra_r);
                    }
                    let sm = self.spill_mem(bl);
                    alu_rm(&mut self.code, alu, x, rd, sm);
                    if let Some(t) = trap {
                        self.emit_trap_jcc(if ty.is_signed() { Cc::O } else { Cc::B }, t);
                    }
                    self.finish_gpr(m.d, dl, rd);
                    return;
                }
                if bits >= 32 && comm && is_spill(al) && bl < SLOT {
                    let rb_r = bl as u8;
                    self.note(Ev::Use(m.a, al));
                    self.note(Ev::Use(m.b, bl));
                    if rd != rb_r {
                        mov_rr(&mut self.code, x, rd, rb_r);
                    }
                    let sm = self.spill_mem(al);
                    alu_rm(&mut self.code, alu, x, rd, sm);
                    if let Some(t) = trap {
                        self.emit_trap_jcc(if ty.is_signed() { Cc::O } else { Cc::B }, t);
                    }
                    self.finish_gpr(m.d, dl, rd);
                    return;
                }

                let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let rb_r = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
                // Choose destination register `work` without clobbering `rb_r`.
                let (work, rhs) = if rd != rb_r {
                    if rd != ra_r {
                        mov_rr(&mut self.code, true, rd, ra_r);
                    }
                    (rd, rb_r)
                } else if comm {
                    (rd, ra_r)
                } else {
                    if ra_r != SCRATCH_G0 {
                        mov_rr(&mut self.code, true, SCRATCH_G0, ra_r);
                    }
                    (SCRATCH_G0, rb_r)
                };
                if matches!(bin, BinOp::And | BinOp::Or | BinOp::Xor) {
                    alu_rr(&mut self.code, alu, x, work, rhs);
                } else {
                    let cc = if ty.is_signed() { Cc::O } else { Cc::B };
                    match bits {
                        8 => {
                            alu8_rr(&mut self.code, alu, work, rhs);
                            if let Some(t) = trap { self.emit_trap_jcc(cc, t); }
                            self.extend_abi(ty, work);
                        }
                        16 => {
                            alu16_rr(&mut self.code, alu, work, rhs);
                            if let Some(t) = trap { self.emit_trap_jcc(cc, t); }
                            self.extend_abi(ty, work);
                        }
                        32 | 64 => {
                            alu_rr(&mut self.code, alu, x, work, rhs);
                            if let Some(t) = trap { self.emit_trap_jcc(cc, t); }
                        }
                        _ => unreachable!(),
                    }
                }
                if work != rd {
                    mov_rr(&mut self.code, true, rd, work);
                }
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::IntBinImm { op: bin, ty, imm, trap } => {
                let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                let bits = ty.bits();
                let x = bits == 64;
                if trap.is_none() && rd != ra_r {
                    if bin == BinOp::Add {
                        lea(&mut self.code, x, rd, Mem::base(ra_r, imm));
                        if bits < 32 { self.extend_abi(ty, rd); }
                        self.finish_gpr(m.d, dl, rd);
                        return;
                    }
                    if bin == BinOp::Sub && imm != i32::MIN {
                        lea(&mut self.code, x, rd, Mem::base(ra_r, -imm));
                        if bits < 32 { self.extend_abi(ty, rd); }
                        self.finish_gpr(m.d, dl, rd);
                        return;
                    }
                }
                if rd != ra_r {
                    mov_rr(&mut self.code, x, rd, ra_r);
                }
                let alu = match bin {
                    BinOp::Add => Alu::Add,
                    BinOp::Sub => Alu::Sub,
                    BinOp::And => Alu::And,
                    BinOp::Or => Alu::Or,
                    BinOp::Xor => Alu::Xor,
                    _ => unreachable!(),
                };
                alu_ri(&mut self.code, alu, x, rd, imm);
                if let Some(t) = trap {
                    self.emit_trap_jcc(if ty.is_signed() { Cc::O } else { Cc::B }, t);
                }
                if bits < 32 && matches!(bin, BinOp::Add | BinOp::Sub) {
                    self.extend_abi(ty, rd);
                }
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::Mul { ty, trap } => {
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                let needs_rax_rdx = ty.bits() < 32 || (trap.is_some() && !ty.is_signed());
                if needs_rax_rdx {
                    let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                    let rb_r = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
                    if rb_r != SCRATCH_G1 {
                        mov_rr(&mut self.code, true, SCRATCH_G1, rb_r);
                    }
                    if ra_r != RAX {
                        mov_rr(&mut self.code, true, RAX, ra_r);
                    }
                    self.note(Ev::Kill(RAX as Loc));
                    self.note(Ev::Kill(RDX as Loc));
                    match (ty.is_signed(), ty.bits()) {
                        (true, 8) => {
                            imul8(&mut self.code, SCRATCH_G1);
                            if let Some(t) = trap { self.emit_trap_jcc(Cc::O, t); }
                            movsx_rr8(&mut self.code, false, RAX, RAX);
                        }
                        (false, 8) => {
                            mul8(&mut self.code, SCRATCH_G1);
                            if let Some(t) = trap { self.emit_trap_jcc(Cc::B, t); }
                            movzx_rr8(&mut self.code, RAX, RAX);
                        }
                        (true, 16) => {
                            imul16(&mut self.code, SCRATCH_G1);
                            if let Some(t) = trap { self.emit_trap_jcc(Cc::O, t); }
                            movsx_rr16(&mut self.code, false, RAX, RAX);
                        }
                        (false, 16) => {
                            mul16(&mut self.code, SCRATCH_G1);
                            if let Some(t) = trap { self.emit_trap_jcc(Cc::B, t); }
                            movzx_rr16(&mut self.code, RAX, RAX);
                        }
                        (false, 32 | 64) => {
                            mul1(&mut self.code, ty.bits() == 64, SCRATCH_G1);
                            if let Some(t) = trap { self.emit_trap_jcc(Cc::B, t); }
                        }
                        _ => unreachable!(),
                    }
                    if rd != RAX {
                        mov_rr(&mut self.code, true, rd, RAX);
                    }
                } else {
                    let x = ty.bits() == 64;
                    let al = ra.at(m.a, i * 2);
                    let bl = ra.at(m.b, i * 2);
                    if is_spill(bl) {
                        let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                        self.note(Ev::Use(m.b, bl));
                        if rd != ra_r {
                            mov_rr(&mut self.code, x, rd, ra_r);
                        }
                        let sm = self.spill_mem(bl);
                        imul_rm(&mut self.code, x, rd, sm);
                    } else if is_spill(al) && bl < SLOT {
                        let rb_r = bl as u8;
                        self.note(Ev::Use(m.a, al));
                        self.note(Ev::Use(m.b, bl));
                        if rd != rb_r {
                            mov_rr(&mut self.code, x, rd, rb_r);
                        }
                        let sm = self.spill_mem(al);
                        imul_rm(&mut self.code, x, rd, sm);
                    } else {
                        let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                        let rb_r = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
                        let rhs = if rd == rb_r {
                            ra_r
                        } else {
                            if rd != ra_r {
                                mov_rr(&mut self.code, x, rd, ra_r);
                            }
                            rb_r
                        };
                        imul_rr(&mut self.code, x, rd, rhs);
                    }
                    if let Some(t) = trap {
                        self.emit_trap_jcc(Cc::O, t);
                    }
                }
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::MulImm { ty, imm, trap } => {
                let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                let x = ty.bits() == 64;
                if trap.is_none() && imm > 0 && (imm as u32).is_power_of_two() {
                    if imm == 1 {
                        if rd != ra_r { mov_rr(&mut self.code, x, rd, ra_r); }
                    } else if imm == 2 {
                        if rd == ra_r {
                            alu_rr(&mut self.code, Alu::Add, x, rd, rd);
                        } else {
                            lea(&mut self.code, x, rd, Mem::index(ra_r, ra_r, 0, 0));
                        }
                    } else {
                        if rd != ra_r { mov_rr(&mut self.code, x, rd, ra_r); }
                        shift_imm(&mut self.code, Shift::Shl, x, rd, imm.trailing_zeros() as u8);
                    }
                } else if trap.is_none() && matches!(imm, 3 | 5 | 9) {
                    let scale = match imm { 3 => 1, 5 => 2, 9 => 3, _ => unreachable!() };
                    lea(&mut self.code, x, rd, Mem::index(ra_r, ra_r, scale, 0));
                } else {
                    imul_rri(&mut self.code, x, rd, ra_r, imm);
                    if let Some(t) = trap {
                        self.emit_trap_jcc(Cc::O, t);
                    }
                }
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::DivRem { is_rem, ty, traps } => {
                let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let rb_r = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                // The divisor stays where it is, unless the operands of the division come there.
                let by = if rb_r == RAX || rb_r == RDX { SCRATCH_G1 } else { rb_r };
                if by != rb_r {
                    mov_rr(&mut self.code, true, by, rb_r);
                }
                if ra_r != RAX {
                    mov_rr(&mut self.code, true, RAX, ra_r);
                }
                self.note(Ev::Kill(RAX as Loc));
                self.note(Ev::Kill(RDX as Loc));
                let x = ty.bits() == 64;
                if let Some((zero_trap, ovf_trap)) = traps {
                    test_rr(&mut self.code, x, by, by);
                    self.emit_trap_jcc(Cc::E, zero_trap);
                    if ty.is_signed() {
                        let min_val: i64 = match ty.bits() {
                            8 => i8::MIN as i64,
                            16 => i16::MIN as i64,
                            32 => i32::MIN as i64,
                            64 => i64::MIN,
                            _ => unreachable!(),
                        };
                        alu_ri(&mut self.code, Alu::Cmp, x, by, -1);
                        let not_neg1 = jcc_rel32(&mut self.code, Cc::NE, 0);
                        if x {
                            mov_imm64(&mut self.code, SCRATCH_G0, min_val as u64);
                            alu_rr(&mut self.code, Alu::Cmp, true, RAX, SCRATCH_G0);
                        } else {
                            alu_ri(&mut self.code, Alu::Cmp, false, RAX, min_val as i32);
                        }
                        self.emit_trap_jcc(Cc::E, ovf_trap);
                        let at = self.here();
                        patch_rel32(&mut self.code, not_neg1, at);
                    }
                }
                // A division of 64 bits takes many times as long as one of 32 bits on older processors, and
                // most numbers are small. (LLVM does the same.)
                if x {
                    if ra_r != RDX { mov_rr(&mut self.code, true, RDX, RAX); }
                    alu_rr(&mut self.code, Alu::Or, true, RDX, by);
                    shift_imm(&mut self.code, Shift::Shr, true, RDX, 32);
                    let large = jcc_rel32(&mut self.code, Cc::NE, 0);
                    div(&mut self.code, false, by); // edx is zero
                    self.divisions.push((large, self.here(), by, ty.is_signed()));
                } else if ty.is_signed() {
                    cdq(&mut self.code);
                    idiv(&mut self.code, false, by);
                } else {
                    alu_rr(&mut self.code, Alu::Xor, false, RDX, RDX);
                    div(&mut self.code, false, by);
                }
                if ty.is_signed() {
                    let res = if is_rem { RDX } else { RAX };
                    if rd != res {
                        mov_rr(&mut self.code, x, rd, res);
                    }
                    self.extend_abi(ty, rd);
                } else {
                    let res = if is_rem { RDX } else { RAX };
                    if rd != res {
                        mov_rr(&mut self.code, x, rd, res);
                    }
                }
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::MulHi { ty } => {
                let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let rb_r = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                if rb_r != SCRATCH_G1 {
                    mov_rr(&mut self.code, true, SCRATCH_G1, rb_r);
                }
                if ra_r != RAX {
                    mov_rr(&mut self.code, true, RAX, ra_r);
                }
                self.note(Ev::Kill(RAX as Loc));
                self.note(Ev::Kill(RDX as Loc));
                let x = ty.bits() == 64;
                if ty.is_signed() {
                    imul1(&mut self.code, x, SCRATCH_G1);
                } else {
                    mul1(&mut self.code, x, SCRATCH_G1);
                }
                if rd != RDX {
                    mov_rr(&mut self.code, true, rd, RDX);
                }
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::ShiftImm { op: bin, ty, count } => {
                let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                let x = ty.bits() == 64;
                if rd != ra_r {
                    mov_rr(&mut self.code, true, rd, ra_r);
                }
                let sop = if bin == BinOp::Shl {
                    Shift::Shl
                } else if ty.is_signed() {
                    Shift::Sar
                } else {
                    Shift::Shr
                };
                if count != 0 {
                    match ty.bits() {
                        8 => { shift8_imm(&mut self.code, sop, rd, count); self.extend_abi(ty, rd); }
                        16 => { shift16_imm(&mut self.code, sop, rd, count); self.extend_abi(ty, rd); }
                        32 | 64 => shift_imm(&mut self.code, sop, x, rd, count),
                        _ => unreachable!(),
                    }
                }
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::ShiftVar { op: bin, ty, trap } => {
                let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let rb_r = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                if ra_r != SCRATCH_G0 {
                    mov_rr(&mut self.code, true, SCRATCH_G0, ra_r);
                }
                if rb_r != RCX {
                    mov_rr(&mut self.code, true, RCX, rb_r);
                }
                self.note(Ev::Kill(RCX as Loc));
                let bits = ty.bits();
                if let Some(t) = trap {
                    alu_ri(&mut self.code, Alu::Cmp, true, RCX, bits as i32);
                    self.emit_trap_jcc(Cc::AE, t);
                }
                let sop = if bin == BinOp::Shl {
                    Shift::Shl
                } else if ty.is_signed() {
                    Shift::Sar
                } else {
                    Shift::Shr
                };
                match bits {
                    8 => {
                        alu_ri(&mut self.code, Alu::And, false, RCX, 7);
                        shift8_cl(&mut self.code, sop, SCRATCH_G0);
                        self.extend_abi(ty, SCRATCH_G0);
                    }
                    16 => {
                        alu_ri(&mut self.code, Alu::And, false, RCX, 15);
                        shift16_cl(&mut self.code, sop, SCRATCH_G0);
                        self.extend_abi(ty, SCRATCH_G0);
                    }
                    32 | 64 => shift_cl(&mut self.code, sop, bits == 64, SCRATCH_G0),
                    _ => unreachable!(),
                }
                if rd != SCRATCH_G0 {
                    mov_rr(&mut self.code, true, rd, SCRATCH_G0);
                }
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::RotateImm { left, ty, count } => {
                let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                if rd != ra_r {
                    mov_rr(&mut self.code, true, rd, ra_r);
                }
                let sop = if left { Shift::Rol } else { Shift::Ror };
                if count != 0 {
                    match ty.bits() {
                        8 => { shift8_imm(&mut self.code, sop, rd, count); self.extend_abi(ty, rd); }
                        16 => { shift16_imm(&mut self.code, sop, rd, count); self.extend_abi(ty, rd); }
                        32 => shift_imm(&mut self.code, sop, false, rd, count),
                        64 => shift_imm(&mut self.code, sop, true, rd, count),
                        _ => unreachable!(),
                    }
                }
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::RotateVar { left, ty } => {
                let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let rb_r = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                if ra_r != SCRATCH_G0 {
                    mov_rr(&mut self.code, true, SCRATCH_G0, ra_r);
                }
                if rb_r != RCX {
                    mov_rr(&mut self.code, true, RCX, rb_r);
                }
                self.note(Ev::Kill(RCX as Loc));
                let sop = if left { Shift::Rol } else { Shift::Ror };
                match ty.bits() {
                    8 => { shift8_cl(&mut self.code, sop, SCRATCH_G0); self.extend_abi(ty, SCRATCH_G0); }
                    16 => { shift16_cl(&mut self.code, sop, SCRATCH_G0); self.extend_abi(ty, SCRATCH_G0); }
                    32 => shift_cl(&mut self.code, sop, false, SCRATCH_G0),
                    64 => shift_cl(&mut self.code, sop, true, SCRATCH_G0),
                    _ => unreachable!(),
                }
                if rd != SCRATCH_G0 {
                    mov_rr(&mut self.code, true, rd, SCRATCH_G0);
                }
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::IntCmp { op: cmp, ty } => {
                let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let bl = ra.at(m.b, i * 2);
                if is_spill(bl) {
                    self.note(Ev::Use(m.b, bl));
                    let sm = self.spill_mem(bl);
                    self.cmp_rm(ty, ra_r, sm);
                } else {
                    let rb_r = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
                    self.cmp_rr(ty, ra_r, rb_r);
                }
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                setcc(&mut self.code, cc_for(cmp, ty.is_signed()), rd);
                if m.n == 0 {
                    movzx_rr8(&mut self.code, rd, rd);
                }
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::IntCmpImm { op: cmp, ty, imm } => {
                let al = ra.at(m.a, i * 2);
                let cc = if is_spill(al) {
                    self.note(Ev::Use(m.a, al));
                    let sm = self.spill_mem(al);
                    self.cmp_mi(ty, sm, imm);
                    cc_for(cmp, ty.is_signed())
                } else {
                    let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                    self.cmp_ri(cmp, ty, ra_r, imm)
                };
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                setcc(&mut self.code, cc, rd);
                if m.n == 0 {
                    movzx_rr8(&mut self.code, rd, rd);
                }
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::FpBin { op: bin, single } => {
                let fop = match bin {
                    BinOp::Add => FpOp::Add,
                    BinOp::Sub => FpOp::Sub,
                    BinOp::Mul => FpOp::Mul,
                    BinOp::Div => FpOp::Div,
                    _ => unreachable!(),
                };
                let comm = matches!(bin, BinOp::Add | BinOp::Mul);
                let al = ra.at(m.a, i * 2);
                let bl = ra.at(m.b, i * 2);
                let (dl, xd) = self.target_xmm(ra, m.d, i);
                if is_spill(bl) {
                    let xa = self.read_xmm(is, ra, m.a, i, SCRATCH_X0);
                    self.note(Ev::Use(m.b, bl));
                    if xd != xa {
                        movaps_rr(&mut self.code, xd, xa);
                    }
                    let sm = self.spill_mem(bl);
                    fp_rm(&mut self.code, fop, single, xd, sm);
                    self.finish_xmm(m.d, dl, xd);
                    return;
                }
                if comm && is_spill(al) && bl < SLOT {
                    let xb = (bl - FLOAT) as u8;
                    self.note(Ev::Use(m.a, al));
                    self.note(Ev::Use(m.b, bl));
                    if xd != xb {
                        movaps_rr(&mut self.code, xd, xb);
                    }
                    let sm = self.spill_mem(al);
                    fp_rm(&mut self.code, fop, single, xd, sm);
                    self.finish_xmm(m.d, dl, xd);
                    return;
                }
                let xa = self.read_xmm(is, ra, m.a, i, SCRATCH_X0);
                let xb = self.read_xmm(is, ra, m.b, i, SCRATCH_X1);
                let (work, rhs) = if xd != xb {
                    if xd != xa {
                        movaps_rr(&mut self.code, xd, xa);
                    }
                    (xd, xb)
                } else if comm {
                    (xd, xa)
                } else {
                    if xa != SCRATCH_X0 {
                        movaps_rr(&mut self.code, SCRATCH_X0, xa);
                    }
                    (SCRATCH_X0, xb)
                };
                fp_rr(&mut self.code, fop, single, work, rhs);
                if work != xd {
                    movaps_rr(&mut self.code, xd, work);
                }
                self.finish_xmm(m.d, dl, xd);
            }
            XOp::VecBin { op: bin, ty } => {
                let op = match bin {
                    BinOp::Add => FpOp::Add,
                    BinOp::Sub => FpOp::Sub,
                    BinOp::Mul => FpOp::Mul,
                    BinOp::Div => FpOp::Div,
                    _ => unreachable!(),
                };
                let comm = matches!(bin, BinOp::Add | BinOp::Mul);
                let single = ty.lane() == Ty::F32;
                self.vec_two(is, ra, m, i, comm, |code, a, b| fp_vec_rr(code, op, single, a, b));
            }
            XOp::Join { ty } => {
                let of: fn(&mut Vec<u8>, u8, u8) = if ty == Ty::F32x2 { unpcklps } else { unpcklpd };
                self.vec_two(is, ra, m, i, false, of);
            }
            XOp::JoinMem { at } => {
                let mem = self.mem_at(is, ra, m, i, at);
                let xa = self.read_xmm(is, ra, m.a, i, SCRATCH_X0);
                let (dl, xd) = self.target_xmm(ra, m.d, i);
                if xd != xa { movaps_rr(&mut self.code, xd, xa); }
                movhpd_rm(&mut self.code, xd, mem);
                self.finish_xmm(m.d, dl, xd);
            }
            XOp::VecSqrt { ty } => {
                let xa = self.read_xmm(is, ra, m.a, i, SCRATCH_X0);
                let (dl, xd) = self.target_xmm(ra, m.d, i);
                fp_vec_rr(&mut self.code, FpOp::Sqrt, ty.lane() == Ty::F32, xd, xa);
                self.finish_xmm(m.d, dl, xd);
            }
            XOp::VecNeg { ty } => {
                let xa = self.read_xmm(is, ra, m.a, i, SCRATCH_X0);
                let (dl, xd) = self.target_xmm(ra, m.d, i);
                if xd != xa { movaps_rr(&mut self.code, xd, xa); }
                if ty.lane() == Ty::F32 {
                    mov_imm32(&mut self.code, false, SCRATCH_G1, i32::MIN);
                    mov_xg(&mut self.code, false, SCRATCH_X1, SCRATCH_G1);
                    shufps(&mut self.code, SCRATCH_X1, SCRATCH_X1, 0);
                } else {
                    mov_imm64(&mut self.code, SCRATCH_G1, 1u64 << 63);
                    mov_xg(&mut self.code, true, SCRATCH_X1, SCRATCH_G1);
                    unpcklpd(&mut self.code, SCRATCH_X1, SCRATCH_X1);
                }
                xorps_rr(&mut self.code, xd, SCRATCH_X1);
                self.finish_xmm(m.d, dl, xd);
            }
            XOp::Half { ty, high } => {
                let xa = self.read_xmm(is, ra, m.a, i, SCRATCH_X0);
                let (dl, xd) = self.target_xmm(ra, m.d, i);
                if xd != xa { movaps_rr(&mut self.code, xd, xa); }
                match ty {
                    _ if !high => {}
                    Ty::F32 => shufps(&mut self.code, xd, xd, 0x55),
                    _ => unpckhpd(&mut self.code, xd, xd),
                }
                self.finish_xmm(m.d, dl, xd);
            }
            XOp::FpCmp { op: cmp, single } => {
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                let ucomi_ab = |s: &mut Self, lhs_v, rhs_v| {
                    let xl = s.read_xmm(is, ra, lhs_v, i, SCRATCH_X0);
                    let rl = ra.at(rhs_v, i * 2);
                    if is_spill(rl) {
                        s.note(Ev::Use(rhs_v, rl));
                        let sm = s.spill_mem(rl);
                        if single { ucomiss_rm(&mut s.code, xl, sm); } else { ucomisd_rm(&mut s.code, xl, sm); }
                    } else {
                        let xr = s.read_xmm(is, ra, rhs_v, i, SCRATCH_X1);
                        if single { ucomiss(&mut s.code, xl, xr); } else { ucomisd(&mut s.code, xl, xr); }
                    }
                };
                match cmp {
                    CmpOp::Eq => {
                        ucomi_ab(self, m.a, m.b);
                        setcc(&mut self.code, Cc::E, SCRATCH_G0);
                        setcc(&mut self.code, Cc::NP, SCRATCH_G1);
                        alu8_rr(&mut self.code, Alu::And, SCRATCH_G0, SCRATCH_G1);
                        movzx_rr8(&mut self.code, rd, SCRATCH_G0);
                    }
                    CmpOp::Ne => {
                        ucomi_ab(self, m.a, m.b);
                        setcc(&mut self.code, Cc::NE, SCRATCH_G0);
                        setcc(&mut self.code, Cc::P, SCRATCH_G1);
                        alu8_rr(&mut self.code, Alu::Or, SCRATCH_G0, SCRATCH_G1);
                        movzx_rr8(&mut self.code, rd, SCRATCH_G0);
                    }
                    CmpOp::Gt => {
                        ucomi_ab(self, m.a, m.b);
                        setcc(&mut self.code, Cc::A, rd);
                        movzx_rr8(&mut self.code, rd, rd);
                    }
                    CmpOp::Ge => {
                        ucomi_ab(self, m.a, m.b);
                        setcc(&mut self.code, Cc::AE, rd);
                        movzx_rr8(&mut self.code, rd, rd);
                    }
                    CmpOp::Lt => {
                        ucomi_ab(self, m.b, m.a);
                        setcc(&mut self.code, Cc::A, rd);
                        movzx_rr8(&mut self.code, rd, rd);
                    }
                    CmpOp::Le => {
                        ucomi_ab(self, m.b, m.a);
                        setcc(&mut self.code, Cc::AE, rd);
                        movzx_rr8(&mut self.code, rd, rd);
                    }
                }
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::Not { ty } => {
                let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                if rd != ra_r {
                    mov_rr(&mut self.code, true, rd, ra_r);
                }
                if ty == Ty::Bool {
                    alu_ri(&mut self.code, Alu::Xor, false, rd, 1);
                } else {
                    not(&mut self.code, ty.bits() == 64, rd);
                    self.extend_abi(ty, rd);
                }
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::Neg { ty, trap } => {
                if ty.is_float() {
                    let xa = self.read_xmm(is, ra, m.a, i, SCRATCH_X0);
                    let (dl, xd) = self.target_xmm(ra, m.d, i);
                    if xd != xa {
                        movaps_rr(&mut self.code, xd, xa);
                    }
                    if ty == Ty::F32 {
                        mov_imm32(&mut self.code, false, SCRATCH_G1, i32::MIN);
                        mov_xg(&mut self.code, false, SCRATCH_X1, SCRATCH_G1);
                        xorps_rr(&mut self.code, xd, SCRATCH_X1);
                    } else {
                        mov_imm64(&mut self.code, SCRATCH_G1, 1u64 << 63);
                        mov_xg(&mut self.code, true, SCRATCH_X1, SCRATCH_G1);
                        xorpd_rr(&mut self.code, xd, SCRATCH_X1);
                    }
                    self.finish_xmm(m.d, dl, xd);
                } else {
                    let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                    let (dl, rd) = self.target_gpr(ra, m.d, i);
                    if rd != ra_r {
                        mov_rr(&mut self.code, true, rd, ra_r);
                    }
                    match ty {
                        Ty::I8 => {
                            neg8(&mut self.code, rd);
                            if let Some(t) = trap { self.emit_trap_jcc(Cc::O, t); }
                            movsx_rr8(&mut self.code, false, rd, rd);
                        }
                        Ty::I16 => {
                            neg16(&mut self.code, rd);
                            if let Some(t) = trap { self.emit_trap_jcc(Cc::O, t); }
                            movsx_rr16(&mut self.code, false, rd, rd);
                        }
                        Ty::I32 => {
                            neg(&mut self.code, false, rd);
                            if let Some(t) = trap { self.emit_trap_jcc(Cc::O, t); }
                        }
                        Ty::I64 => {
                            neg(&mut self.code, true, rd);
                            if let Some(t) = trap { self.emit_trap_jcc(Cc::O, t); }
                        }
                        _ => unreachable!(),
                    }
                    self.finish_gpr(m.d, dl, rd);
                }
            }
            XOp::Cast { from, to } => self.emit_cast(is, ra, m, i, from, to),
            XOp::Bits { to_float: true, wide } => {
                let a = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let (dl, xd) = self.target_xmm(ra, m.d, i);
                mov_xg(&mut self.code, wide, xd, a);
                self.finish_xmm(m.d, dl, xd);
            }
            XOp::Bits { to_float: false, wide } => {
                let xa = self.read_xmm(is, ra, m.a, i, SCRATCH_X0);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                mov_gx(&mut self.code, wide, rd, xa);
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::Select { ty } => self.emit_select(is, ra, m, i, ty),
            XOp::SelectCmp { op: cmp, cmp_ty } => {
                let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let bl = ra.at(m.b, i * 2);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                let cc = cc_for(cmp, cmp_ty.is_signed());
                if is_spill(bl) && rd == ra_r {
                    self.note(Ev::Use(m.b, bl));
                    let sm = self.spill_mem(bl);
                    self.cmp_rm(cmp_ty, ra_r, sm);
                    cmovcc_rm(&mut self.code, cc.invert(), true, rd, sm);
                } else {
                    let rb_r = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
                    self.cmp_rr(cmp_ty, ra_r, rb_r);
                    if rd == ra_r {
                        cmovcc(&mut self.code, cc.invert(), true, rd, rb_r);
                    } else if rd == rb_r {
                        cmovcc(&mut self.code, cc, true, rd, ra_r);
                    } else {
                        mov_rr(&mut self.code, true, rd, rb_r);
                        cmovcc(&mut self.code, cc, true, rd, ra_r);
                    }
                }
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::SelectCmpImm { op: cmp, cmp_ty, imm } => {
                let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let rb_r = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                let cl = ra.at(m.c, i * 2);
                let cc = if cl < SLOT {
                    self.note(Ev::Use(m.c, cl));
                    self.cmp_ri(cmp, cmp_ty, cl as u8, imm)
                } else {
                    debug_assert!(is_spill(cl));
                    self.note(Ev::Use(m.c, cl));
                    let sm = self.spill_mem(cl);
                    self.cmp_mi(cmp_ty, sm, imm);
                    cc_for(cmp, cmp_ty.is_signed())
                };
                if rd == ra_r {
                    cmovcc(&mut self.code, cc.invert(), true, rd, rb_r);
                } else if rd == rb_r {
                    cmovcc(&mut self.code, cc, true, rd, ra_r);
                } else {
                    mov_rr(&mut self.code, true, rd, rb_r);
                    cmovcc(&mut self.code, cc, true, rd, ra_r);
                }
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::FloatUnary { op: fop, single } => {
                let xa = self.read_xmm(is, ra, m.a, i, SCRATCH_X0);
                let (dl, xd) = self.target_xmm(ra, m.d, i);
                match fop {
                    FloatOp::Sqrt => {
                        // `sqrt` keeps the upper part of `xd`: from `xd` itself it waits for nothing else.
                        if xd != xa {
                            movaps_rr(&mut self.code, xd, xa);
                        }
                        fp_rr(&mut self.code, FpOp::Sqrt, single, xd, xd);
                    }
                    FloatOp::Abs => {
                        if xd != xa {
                            movaps_rr(&mut self.code, xd, xa);
                        }
                        if single {
                            mov_imm32(&mut self.code, false, SCRATCH_G1, 0x7FFF_FFFF);
                            mov_xg(&mut self.code, false, SCRATCH_X1, SCRATCH_G1);
                            andps_rr(&mut self.code, xd, SCRATCH_X1);
                        } else {
                            mov_imm64(&mut self.code, SCRATCH_G1, 0x7FFF_FFFF_FFFF_FFFF);
                            mov_xg(&mut self.code, true, SCRATCH_X1, SCRATCH_G1);
                            andpd_rr(&mut self.code, xd, SCRATCH_X1);
                        }
                    }
                    _ => unreachable!(),
                }
                self.finish_xmm(m.d, dl, xd);
            }
            XOp::Bit { op: bop, ty } => self.emit_bit(is, ra, m, i, bop, ty),
            XOp::Load { ty, off } => {
                let base = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let mem = Mem::base(base, off);
                self.emit_load_mem(ra, m.d, i, ty, mem);
            }
            XOp::LoadIdx { ty, scale, off } => {
                let base = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let idx = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
                self.emit_load_mem(ra, m.d, i, ty, Mem::index(base, idx, scale, off));
            }
            XOp::LoadSlotIdx { ty, slot, scale, off } => {
                let idx = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let disp = self.slot_offs[slot as usize] + off;
                self.emit_load_mem(ra, m.d, i, ty, Mem::index(RBP, idx, scale, disp));
            }
            XOp::Store { ty, off } => {
                let base = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let mem = Mem::base(base, off);
                self.emit_store_mem(is, ra, m.c, i, ty, mem, SCRATCH_G1);
            }
            XOp::StoreIdx { ty, scale, off } => {
                // The value first: a float constant is made in SCRATCH_G1, which `idx` may take.
                let xc = if ty.is_float() { self.read_xmm(is, ra, m.c, i, SCRATCH_X1) } else { 0 };
                let base = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let idx = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
                if ty.is_float() {
                    self.emit_store_xmm(ty, Mem::index(base, idx, scale, off), xc);
                } else {
                    let cl = ra.at(m.c, i * 2);
                    if cl < SLOT {
                        self.emit_store_mem(is, ra, m.c, i, ty, Mem::index(base, idx, scale, off), SCRATCH_G1);
                    } else if base != SCRATCH_G0 && idx != SCRATCH_G0 {
                        self.emit_store_mem(is, ra, m.c, i, ty, Mem::index(base, idx, scale, off), SCRATCH_G0);
                    } else if base != SCRATCH_G1 && idx != SCRATCH_G1 {
                        self.emit_store_mem(is, ra, m.c, i, ty, Mem::index(base, idx, scale, off), SCRATCH_G1);
                    } else {
                        // All 3 operands spilled/remat: fold address into SCRATCH_G0 to free SCRATCH_G1.
                        lea(&mut self.code, true, SCRATCH_G0, Mem::index(base, idx, scale, off));
                        self.held = 1 << SCRATCH_G0;
                        self.emit_store_mem(is, ra, m.c, i, ty, Mem::base(SCRATCH_G0, 0), SCRATCH_G1);
                    }
                }
            }
            XOp::StoreSlotIdx { ty, slot, scale, off } => {
                let idx = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let disp = self.slot_offs[slot as usize] + off;
                self.emit_store_mem(is, ra, m.c, i, ty, Mem::index(RBP, idx, scale, disp), SCRATCH_G1);
            }
            XOp::StoreImm { ty, off, imm } => {
                let base = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                self.emit_store_imm(ty, Mem::base(base, off), imm);
            }
            XOp::StoreIdxImm { ty, scale, off, imm } => {
                let base = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let idx = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
                self.emit_store_imm(ty, Mem::index(base, idx, scale, off), imm);
            }
            XOp::StoreSlotImm { ty, slot, off, imm } => {
                let disp = self.slot_offs[slot as usize] + off;
                self.emit_store_imm(ty, Mem::base(RBP, disp), imm);
            }
            XOp::LeaIdx { scale, off } => {
                let base = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let idx = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                lea(&mut self.code, true, rd, Mem::index(base, idx, scale, off));
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::LeaSlotIdx { slot, scale, off } => {
                let idx = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                let disp = self.slot_offs[slot as usize] + off;
                lea(&mut self.code, true, rd, Mem::index(RBP, idx, scale, disp));
                self.finish_gpr(m.d, dl, rd);
            }
            XOp::BranchCmp { .. }
            | XOp::BranchCmpImm { .. }
            | XOp::BranchTest { .. }
            | XOp::BranchAnd { .. }
            | XOp::BranchFpCmp { .. }
            | XOp::BranchCmpMem { .. } | XOp::BranchCmpMemImm { .. } | XOp::BranchFpCmpMem { .. }
            | XOp::Sums(_) | XOp::Packet(_) => unreachable!("handled in emit_branch/emit_packet"),
        }
    }

    /// An operation of two registers of 16 bytes; it changes the first one.
    fn vec_two(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32, comm: bool, op: impl Fn(&mut Vec<u8>, u8, u8)) {
        let xa = self.read_xmm(is, ra, m.a, i, SCRATCH_X0);
        let xb = if m.b == m.a { xa } else { self.read_xmm(is, ra, m.b, i, SCRATCH_X1) };
        let (dl, xd) = self.target_xmm(ra, m.d, i);
        if xd != xb || xa == xb {
            if xd != xa { movaps_rr(&mut self.code, xd, xa); }
            op(&mut self.code, xd, if xa == xb { xd } else { xb });
        } else if comm {
            op(&mut self.code, xd, xa);
        } else {
            if xa != SCRATCH_X0 { movaps_rr(&mut self.code, SCRATCH_X0, xa); }
            op(&mut self.code, SCRATCH_X0, xb);
            movaps_rr(&mut self.code, xd, SCRATCH_X0);
        }
        self.finish_xmm(m.d, dl, xd);
    }

    fn emit_store_imm(&mut self, ty: Ty, mem: Mem, imm: i32) {
        match ty.size() {
            1 => mov_mi8(&mut self.code, mem, imm as i8),
            2 => mov_mi16(&mut self.code, mem, imm as i16),
            4 => mov_mi(&mut self.code, false, mem, imm),
            8 => mov_mi(&mut self.code, true, mem, imm),
            _ => unreachable!(),
        }
    }

    fn emit_load_mem(&mut self, ra: &Ra, d: u32, i: u32, ty: Ty, mem: Mem) {
        if ty.is_float() {
            let (dl, xd) = self.target_xmm(ra, d, i);
            if ty.size() == 16 {
                movdqu_rm(&mut self.code, xd, mem);
            } else if ty == Ty::F32 {
                movss_rm(&mut self.code, xd, mem);
            } else {
                movsd_rm(&mut self.code, xd, mem);
            }
            self.finish_xmm(d, dl, xd);
        } else {
            let (dl, rd) = self.target_gpr(ra, d, i);
            match ty {
                Ty::I8 => movsx_rm8(&mut self.code, false, rd, mem),
                Ty::I16 => movsx_rm16(&mut self.code, false, rd, mem),
                Ty::U8 | Ty::Bool => movzx_rm8(&mut self.code, rd, mem),
                Ty::U16 => movzx_rm16(&mut self.code, rd, mem),
                Ty::I32 | Ty::U32 => mov_rm(&mut self.code, false, rd, mem),
                Ty::I64 | Ty::U64 | Ty::Usize => mov_rm(&mut self.code, true, rd, mem),
                _ => unreachable!(),
            }
            self.finish_gpr(d, dl, rd);
        }
    }

    fn emit_store_xmm(&mut self, ty: Ty, mem: Mem, x: u8) {
        if ty.size() == 16 {
            movdqu_mr(&mut self.code, mem, x);
        } else if ty == Ty::F32 {
            movss_mr(&mut self.code, mem, x);
        } else {
            movsd_mr(&mut self.code, mem, x);
        }
    }

    fn emit_store_mem(&mut self, is: &Isel, ra: &Ra, c: u32, i: u32, ty: Ty, mem: Mem, scratch: u8) {
        if ty.is_float() {
            let xc = self.read_xmm(is, ra, c, i, SCRATCH_X1);
            self.emit_store_xmm(ty, mem, xc);
        } else {
            let rc = self.read_gpr(is, ra, c, i, scratch);
            match ty.size() {
                1 => mov_mr8(&mut self.code, mem, rc),
                2 => mov_mr16(&mut self.code, mem, rc),
                4 => mov_mr(&mut self.code, false, mem, rc),
                8 => mov_mr(&mut self.code, true, mem, rc),
                _ => unreachable!(),
            }
        }
    }

    fn emit_slot(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32) {
        let off = self.place_off(is.places[m.n as usize]);
        let mem = Mem::base(RBP, off);
        let ty = ty_from_u32(m.enc);
        let v = if m.fl & STORES != 0 { m.c } else { m.d };
        let home = if v == NONE { NONE } else { ra.home_of(v) };
        let there = home != NONE && self.spill_mem(home) == mem;
        if m.fl & STORES != 0 {
            // It has been there since it was made.
            if there { return self.note(Ev::Use(v, home)) }
            self.emit_store_mem(is, ra, m.c, i, ty, mem, SCRATCH_G0);
        } else {
            debug_assert!(home == NONE || there);
            let l = ra.at(v, i * 2 + 1);
            if there && l == home { return self.note(Ev::Def(v, home)) }
            self.emit_load_mem(ra, m.d, i, ty, mem);
            if there { self.note(Ev::Move(home, l, Con::Num(0))) }
        }
    }

    /// Compare two registers; for bytes, nothing above them counts.
    fn cmp_rr(&mut self, ty: Ty, a: u8, b: u8) {
        if ty.size() == 1 { alu8_rr(&mut self.code, Alu::Cmp, a, b); } else { alu_rr(&mut self.code, Alu::Cmp, ty.bits() == 64, a, b); }
    }

    fn cmp_rm(&mut self, ty: Ty, a: u8, mem: Mem) {
        if ty.size() == 1 { alu8_rm(&mut self.code, Alu::Cmp, a, mem); } else { alu_rm(&mut self.code, Alu::Cmp, ty.bits() == 64, a, mem); }
    }

    fn cmp_mi(&mut self, ty: Ty, mem: Mem, imm: i32) {
        if ty.size() == 1 { alu8_mi(&mut self.code, Alu::Cmp, mem, imm as i8); } else { alu_mi(&mut self.code, Alu::Cmp, ty.bits() == 64, mem, imm); }
    }

    /// Compare a register with a number. Returns the condition for `op`.
    fn cmp_ri(&mut self, op: CmpOp, ty: Ty, r: u8, imm: i32) -> Cc {
        if imm == 0 && (matches!(op, CmpOp::Eq | CmpOp::Ne) || (ty.is_signed() && matches!(op, CmpOp::Lt | CmpOp::Ge))) {
            if ty.size() == 1 { test8_rr(&mut self.code, r, r); } else { test_rr(&mut self.code, ty.bits() == 64, r, r); }
            return match op {
                CmpOp::Eq => Cc::E,
                CmpOp::Ne => Cc::NE,
                CmpOp::Lt => Cc::S,
                _ => Cc::NS,
            };
        }
        if ty.size() == 1 { alu8_ri(&mut self.code, Alu::Cmp, r, imm as i8); } else { alu_ri(&mut self.code, Alu::Cmp, ty.bits() == 64, r, imm); }
        cc_for(op, ty.is_signed())
    }

    fn emit_cast(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32, from: Ty, to: Ty) {
        if from == to {
            if from.is_float() {
                let xa = self.read_xmm(is, ra, m.a, i, SCRATCH_X0);
                let (dl, xd) = self.target_xmm(ra, m.d, i);
                if xd != xa { movaps_rr(&mut self.code, xd, xa); }
                self.finish_xmm(m.d, dl, xd);
            } else {
                let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                if rd != ra_r { mov_rr(&mut self.code, true, rd, ra_r); }
                self.finish_gpr(m.d, dl, rd);
            }
            return;
        }
        if from.is_float() && to.is_float() {
            let xa = self.read_xmm(is, ra, m.a, i, SCRATCH_X0);
            let (dl, xd) = self.target_xmm(ra, m.d, i);
            if xd != xa {
                pxor(&mut self.code, xd, xd); // the conversion keeps the upper part of `xd`
            }
            if from == Ty::F32 {
                cvtss2sd(&mut self.code, xd, xa);
            } else {
                cvtsd2ss(&mut self.code, xd, xa);
            }
            self.finish_xmm(m.d, dl, xd);
            return;
        }
        if to.is_float() {
            let single = to == Ty::F32;
            let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
            let (dl, xd) = self.target_xmm(ra, m.d, i);
            pxor(&mut self.code, xd, xd); // the conversion keeps the upper part of `xd`
            match from {
                Ty::I8 | Ty::I16 | Ty::I32 => cvtsi2fp(&mut self.code, single, false, xd, ra_r),
                Ty::I64 | Ty::U8 | Ty::U16 | Ty::U32 | Ty::Bool => {
                    cvtsi2fp(&mut self.code, single, true, xd, ra_r);
                }
                Ty::U64 | Ty::Usize => {
                    test_rr(&mut self.code, true, ra_r, ra_r);
                    let neg = jcc_rel32(&mut self.code, Cc::S, 0);
                    cvtsi2fp(&mut self.code, single, true, xd, ra_r);
                    let done = jmp_rel32(&mut self.code, 0);
                    let neg_at = self.here();
                    patch_rel32(&mut self.code, neg, neg_at);
                    mov_rr(&mut self.code, true, SCRATCH_G0, ra_r);
                    mov_rr(&mut self.code, true, SCRATCH_G1, ra_r);
                    shift_imm(&mut self.code, Shift::Shr, true, SCRATCH_G0, 1);
                    alu_ri(&mut self.code, Alu::And, false, SCRATCH_G1, 1);
                    alu_rr(&mut self.code, Alu::Or, true, SCRATCH_G0, SCRATCH_G1);
                    cvtsi2fp(&mut self.code, single, true, xd, SCRATCH_G0);
                    fp_rr(&mut self.code, FpOp::Add, single, xd, xd);
                    let done_at = self.here();
                    patch_rel32(&mut self.code, done, done_at);
                }
                _ => unreachable!(),
            }
            self.finish_xmm(m.d, dl, xd);
            return;
        }
        if from.is_float() {
            let xa = self.read_xmm(is, ra, m.a, i, SCRATCH_X0);
            let (dl, rd) = self.target_gpr(ra, m.d, i);
            // Widen f32 -> f64 into SCRATCH_X0 so one exact saturating path covers both widths.
            if from == Ty::F32 {
                cvtss2sd(&mut self.code, SCRATCH_X0, xa);
            } else if xa != SCRATCH_X0 {
                movaps_rr(&mut self.code, SCRATCH_X0, xa);
            }
            match to {
                Ty::U64 | Ty::Usize => {
                    mov_imm64(&mut self.code, SCRATCH_G1, (9223372036854775808.0f64).to_bits());
                    mov_xg(&mut self.code, true, SCRATCH_X1, SCRATCH_G1);
                    ucomisd(&mut self.code, SCRATCH_X0, SCRATCH_X1);
                    let is_nan = jcc_rel32(&mut self.code, Cc::P, 0);
                    let ge_2p63 = jcc_rel32(&mut self.code, Cc::AE, 0);
                    pxor(&mut self.code, SCRATCH_X1, SCRATCH_X1);
                    ucomisd(&mut self.code, SCRATCH_X0, SCRATCH_X1);
                    let le_zero = jcc_rel32(&mut self.code, Cc::BE, 0);
                    cvttfp2si(&mut self.code, false, true, rd, SCRATCH_X0);
                    let done1 = jmp_rel32(&mut self.code, 0);

                    let ge_at = self.here();
                    patch_rel32(&mut self.code, ge_2p63, ge_at);
                    mov_imm64(&mut self.code, SCRATCH_G1, (18446744073709551616.0f64).to_bits());
                    mov_xg(&mut self.code, true, SCRATCH_X1, SCRATCH_G1);
                    ucomisd(&mut self.code, SCRATCH_X0, SCRATCH_X1);
                    let ge_2p64 = jcc_rel32(&mut self.code, Cc::AE, 0);
                    mov_imm64(&mut self.code, SCRATCH_G1, (9223372036854775808.0f64).to_bits());
                    mov_xg(&mut self.code, true, SCRATCH_X1, SCRATCH_G1);
                    fp_rr(&mut self.code, FpOp::Sub, false, SCRATCH_X0, SCRATCH_X1);
                    cvttfp2si(&mut self.code, false, true, rd, SCRATCH_X0);
                    mov_imm64(&mut self.code, SCRATCH_G1, 1u64 << 63);
                    alu_rr(&mut self.code, Alu::Add, true, rd, SCRATCH_G1);
                    let done2 = jmp_rel32(&mut self.code, 0);

                    let sat_max = self.here();
                    patch_rel32(&mut self.code, ge_2p64, sat_max);
                    mov_imm32(&mut self.code, true, rd, -1);
                    let done3 = jmp_rel32(&mut self.code, 0);

                    let sat_zero = self.here();
                    patch_rel32(&mut self.code, is_nan, sat_zero);
                    patch_rel32(&mut self.code, le_zero, sat_zero);
                    alu_rr(&mut self.code, Alu::Xor, false, rd, rd);

                    let done_at = self.here();
                    patch_rel32(&mut self.code, done1, done_at);
                    patch_rel32(&mut self.code, done2, done_at);
                    patch_rel32(&mut self.code, done3, done_at);
                }
                _ => {
                    cvttfp2si(&mut self.code, false, true, rd, SCRATCH_X0);
                    mov_imm64(&mut self.code, SCRATCH_G1, (9223372036854775808.0f64).to_bits());
                    mov_xg(&mut self.code, true, SCRATCH_X1, SCRATCH_G1);
                    ucomisd(&mut self.code, SCRATCH_X0, SCRATCH_X1);
                    let is_nan = jcc_rel32(&mut self.code, Cc::P, 0);
                    let not_hi = jcc_rel32(&mut self.code, Cc::B, 0);
                    mov_imm64(&mut self.code, rd, i64::MAX as u64);
                    let done1 = jmp_rel32(&mut self.code, 0);
                    let nan_at = self.here();
                    patch_rel32(&mut self.code, is_nan, nan_at);
                    alu_rr(&mut self.code, Alu::Xor, false, rd, rd);
                    let done_at = self.here();
                    patch_rel32(&mut self.code, not_hi, done_at);
                    patch_rel32(&mut self.code, done1, done_at);

                    if to != Ty::I64 {
                        let (lo, hi): (i64, i64) = match to {
                            Ty::I8 => (i8::MIN as i64, i8::MAX as i64),
                            Ty::I16 => (i16::MIN as i64, i16::MAX as i64),
                            Ty::I32 => (i32::MIN as i64, i32::MAX as i64),
                            Ty::U8 => (0, u8::MAX as i64),
                            Ty::U16 => (0, u16::MAX as i64),
                            Ty::U32 => (0, u32::MAX as i64),
                            _ => unreachable!(),
                        };
                        mov_imm(&mut self.code, SCRATCH_G1, lo as u64, true);
                        alu_rr(&mut self.code, Alu::Cmp, true, rd, SCRATCH_G1);
                        cmovcc(&mut self.code, Cc::L, true, rd, SCRATCH_G1);
                        mov_imm(&mut self.code, SCRATCH_G1, hi as u64, true);
                        alu_rr(&mut self.code, Alu::Cmp, true, rd, SCRATCH_G1);
                        cmovcc(&mut self.code, Cc::G, true, rd, SCRATCH_G1);
                        self.extend_abi(to, rd);
                    }
                }
            }
            self.finish_gpr(m.d, dl, rd);
            return;
        }
        // Int -> Int
        let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
        let (dl, rd) = self.target_gpr(ra, m.d, i);
        // Garbage above the operand: only its own bits count.
        if m.n != 0 && to.size() > from.size() {
            let x = to.size() == 8;
            match from {
                Ty::I8 => movsx_rr8(&mut self.code, x, rd, ra_r),
                Ty::I16 => movsx_rr16(&mut self.code, x, rd, ra_r),
                Ty::U16 => movzx_rr16(&mut self.code, rd, ra_r),
                _ => movzx_rr8(&mut self.code, rd, ra_r),
            }
            // To u16: the 16 bits of an extended i8.
            if to == Ty::U16 && from == Ty::I8 {
                self.extend_abi(to, rd);
            }
            self.finish_gpr(m.d, dl, rd);
            return;
        }
        match (from, to) {
            (Ty::I8 | Ty::I16 | Ty::I32, Ty::I64 | Ty::U64 | Ty::Usize) => {
                movsxd_rr(&mut self.code, rd, ra_r);
            }
            (_, Ty::I8) => movsx_rr8(&mut self.code, false, rd, ra_r),
            (_, Ty::I16) => movsx_rr16(&mut self.code, false, rd, ra_r),
            (_, Ty::U8) => movzx_rr8(&mut self.code, rd, ra_r),
            (_, Ty::U16) => movzx_rr16(&mut self.code, rd, ra_r),
            // Also clears the upper half.
            (_, Ty::I32 | Ty::U32) => mov_rr(&mut self.code, false, rd, ra_r),
            (Ty::U32, _) => mov_rr(&mut self.code, false, rd, ra_r),
            _ => {
                if rd != ra_r {
                    mov_rr(&mut self.code, true, rd, ra_r);
                }
                self.extend_abi(to, rd);
            }
        }
        self.finish_gpr(m.d, dl, rd);
    }

    fn emit_select(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32, ty: Ty) {
        let cl = ra.at(m.c, i * 2);
        if ty.is_float() {
            let xa = self.read_xmm(is, ra, m.a, i, SCRATCH_X0);
            let xb = self.read_xmm(is, ra, m.b, i, SCRATCH_X1);
            let rc = self.read_gpr(is, ra, m.c, i, SCRATCH_G0);
            let (dl, xd) = self.target_xmm(ra, m.d, i);
            test8_rr(&mut self.code, rc, rc);
            let pick_b = jcc_rel32(&mut self.code, Cc::E, 0);
            if xd != xa { movaps_rr(&mut self.code, xd, xa); }
            let done = jmp_rel32(&mut self.code, 0);
            let b_at = self.here();
            patch_rel32(&mut self.code, pick_b, b_at);
            if xd != xb { movaps_rr(&mut self.code, xd, xb); }
            let done_at = self.here();
            patch_rel32(&mut self.code, done, done_at);
            self.finish_xmm(m.d, dl, xd);
            return;
        }
        let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
        let bl = ra.at(m.b, i * 2);
        let (dl, rd) = self.target_gpr(ra, m.d, i);
        let b_spill = is_spill(bl) && rd == ra_r;
        let rb_r = if b_spill {
            self.note(Ev::Use(m.b, bl));
            0
        } else {
            self.read_gpr(is, ra, m.b, i, SCRATCH_G1)
        };
        // Set flags from `cond` without clobbering `ra_r` or `rb_r`.
        if cl < SLOT {
            self.note(Ev::Use(m.c, cl));
            test8_rr(&mut self.code, cl as u8, cl as u8);
        } else if cl == REMAT {
            let Con::Num(v) = is.vregs[m.c as usize].con else { unreachable!() };
            if v == 0 {
                if b_spill {
                    let sm = self.spill_mem(bl);
                    mov_rm(&mut self.code, true, rd, sm);
                } else if rd != rb_r {
                    mov_rr(&mut self.code, true, rd, rb_r);
                }
            } else if rd != ra_r {
                mov_rr(&mut self.code, true, rd, ra_r);
            }
            self.finish_gpr(m.d, dl, rd);
            return;
        } else {
            self.note(Ev::Use(m.c, cl));
            let sm = self.spill_mem(cl);
            alu8_mi(&mut self.code, Alu::Cmp, sm, 0);
        }
        if b_spill {
            let sm = self.spill_mem(bl);
            cmovcc_rm(&mut self.code, Cc::E, true, rd, sm);
        } else if rd == ra_r {
            cmovcc(&mut self.code, Cc::E, true, rd, rb_r);
        } else if rd == rb_r {
            cmovcc(&mut self.code, Cc::NE, true, rd, ra_r);
        } else {
            mov_rr(&mut self.code, true, rd, rb_r);
            cmovcc(&mut self.code, Cc::NE, true, rd, ra_r);
        }
        self.finish_gpr(m.d, dl, rd);
    }

    fn emit_bit(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32, op: BitOp, ty: Ty) {
        let bits = ty.bits();
        let x = bits == 64;
        let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
        let (dl, rd) = self.target_gpr(ra, m.d, i);
        match op {
            BitOp::LeadingZeros => {
                // Zero-extend narrow signed types into SCRATCH_G0 before `bsr`.
                match bits {
                    8 => movzx_rr8(&mut self.code, SCRATCH_G0, ra_r),
                    16 => movzx_rr16(&mut self.code, SCRATCH_G0, ra_r),
                    32 => if ra_r != SCRATCH_G0 { mov_rr(&mut self.code, false, SCRATCH_G0, ra_r); },
                    64 => if ra_r != SCRATCH_G0 { mov_rr(&mut self.code, true, SCRATCH_G0, ra_r); },
                    _ => unreachable!(),
                }
                test_rr(&mut self.code, x, SCRATCH_G0, SCRATCH_G0);
                let is_zero = jcc_rel32(&mut self.code, Cc::E, 0);
                bsr(&mut self.code, x, SCRATCH_G1, SCRATCH_G0);
                mov_imm32(&mut self.code, false, rd, (bits - 1) as i32);
                alu_rr(&mut self.code, Alu::Sub, false, rd, SCRATCH_G1);
                let done = jmp_rel32(&mut self.code, 0);
                let z = self.here();
                patch_rel32(&mut self.code, is_zero, z);
                mov_imm32(&mut self.code, false, rd, bits as i32);
                let d = self.here();
                patch_rel32(&mut self.code, done, d);
            }
            BitOp::TrailingZeros => {
                match bits {
                    8 => movzx_rr8(&mut self.code, SCRATCH_G0, ra_r),
                    16 => movzx_rr16(&mut self.code, SCRATCH_G0, ra_r),
                    32 => if ra_r != SCRATCH_G0 { mov_rr(&mut self.code, false, SCRATCH_G0, ra_r); },
                    64 => if ra_r != SCRATCH_G0 { mov_rr(&mut self.code, true, SCRATCH_G0, ra_r); },
                    _ => unreachable!(),
                }
                test_rr(&mut self.code, x, SCRATCH_G0, SCRATCH_G0);
                let is_zero = jcc_rel32(&mut self.code, Cc::E, 0);
                bsf(&mut self.code, x, rd, SCRATCH_G0);
                let done = jmp_rel32(&mut self.code, 0);
                let z = self.here();
                patch_rel32(&mut self.code, is_zero, z);
                mov_imm32(&mut self.code, false, rd, bits as i32);
                let d = self.here();
                patch_rel32(&mut self.code, done, d);
            }
            BitOp::CountOnes => {
                // SWAR popcount (x86-64 v1 baseline: no POPCNT). Clobbers RAX.
                match bits {
                    8 => movzx_rr8(&mut self.code, RAX, ra_r),
                    16 => movzx_rr16(&mut self.code, RAX, ra_r),
                    32 => if ra_r != RAX { mov_rr(&mut self.code, false, RAX, ra_r); },
                    64 => if ra_r != RAX { mov_rr(&mut self.code, true, RAX, ra_r); },
                    _ => unreachable!(),
                }
                self.note(Ev::Kill(RAX as Loc));
                if x {
                    mov_rr(&mut self.code, true, SCRATCH_G0, RAX);
                    shift_imm(&mut self.code, Shift::Shr, true, SCRATCH_G0, 1);
                    mov_imm64(&mut self.code, SCRATCH_G1, 0x5555_5555_5555_5555);
                    alu_rr(&mut self.code, Alu::And, true, SCRATCH_G0, SCRATCH_G1);
                    alu_rr(&mut self.code, Alu::Sub, true, RAX, SCRATCH_G0);

                    mov_rr(&mut self.code, true, SCRATCH_G0, RAX);
                    shift_imm(&mut self.code, Shift::Shr, true, SCRATCH_G0, 2);
                    mov_imm64(&mut self.code, SCRATCH_G1, 0x3333_3333_3333_3333);
                    alu_rr(&mut self.code, Alu::And, true, RAX, SCRATCH_G1);
                    alu_rr(&mut self.code, Alu::And, true, SCRATCH_G0, SCRATCH_G1);
                    alu_rr(&mut self.code, Alu::Add, true, RAX, SCRATCH_G0);

                    mov_rr(&mut self.code, true, SCRATCH_G0, RAX);
                    shift_imm(&mut self.code, Shift::Shr, true, SCRATCH_G0, 4);
                    alu_rr(&mut self.code, Alu::Add, true, RAX, SCRATCH_G0);
                    mov_imm64(&mut self.code, SCRATCH_G1, 0x0F0F_0F0F_0F0F_0F0F);
                    alu_rr(&mut self.code, Alu::And, true, RAX, SCRATCH_G1);
                    mov_imm64(&mut self.code, SCRATCH_G1, 0x0101_0101_0101_0101);
                    imul_rr(&mut self.code, true, RAX, SCRATCH_G1);
                    shift_imm(&mut self.code, Shift::Shr, true, RAX, 56);
                } else {
                    mov_rr(&mut self.code, false, SCRATCH_G0, RAX);
                    shift_imm(&mut self.code, Shift::Shr, false, SCRATCH_G0, 1);
                    alu_ri(&mut self.code, Alu::And, false, SCRATCH_G0, 0x5555_5555);
                    alu_rr(&mut self.code, Alu::Sub, false, RAX, SCRATCH_G0);

                    mov_rr(&mut self.code, false, SCRATCH_G0, RAX);
                    shift_imm(&mut self.code, Shift::Shr, false, SCRATCH_G0, 2);
                    alu_ri(&mut self.code, Alu::And, false, RAX, 0x3333_3333);
                    alu_ri(&mut self.code, Alu::And, false, SCRATCH_G0, 0x3333_3333);
                    alu_rr(&mut self.code, Alu::Add, false, RAX, SCRATCH_G0);

                    mov_rr(&mut self.code, false, SCRATCH_G0, RAX);
                    shift_imm(&mut self.code, Shift::Shr, false, SCRATCH_G0, 4);
                    alu_rr(&mut self.code, Alu::Add, false, RAX, SCRATCH_G0);
                    alu_ri(&mut self.code, Alu::And, false, RAX, 0x0F0F_0F0F);
                    imul_rri(&mut self.code, false, RAX, RAX, 0x0101_0101);
                    shift_imm(&mut self.code, Shift::Shr, false, RAX, 24);
                }
                if rd != RAX {
                    mov_rr(&mut self.code, false, rd, RAX);
                }
            }
            BitOp::SwapBytes => {
                if rd != ra_r {
                    mov_rr(&mut self.code, true, rd, ra_r);
                }
                match bits {
                    8 => self.extend_abi(ty, rd),
                    16 => { shift16_imm(&mut self.code, Shift::Rol, rd, 8); self.extend_abi(ty, rd); }
                    32 => bswap(&mut self.code, false, rd),
                    64 => bswap(&mut self.code, true, rd),
                    _ => unreachable!(),
                }
            }
            BitOp::ReverseBits => {
                if ra_r != RAX {
                    mov_rr(&mut self.code, true, RAX, ra_r);
                }
                self.note(Ev::Kill(RAX as Loc));
                if x {
                    for (mask_lo, sh) in [
                        (0x5555_5555_5555_5555u64, 1u8),
                        (0x3333_3333_3333_3333u64, 2u8),
                        (0x0F0F_0F0F_0F0F_0F0Fu64, 4u8),
                    ] {
                        mov_imm64(&mut self.code, SCRATCH_G1, mask_lo);
                        mov_rr(&mut self.code, true, SCRATCH_G0, RAX);
                        shift_imm(&mut self.code, Shift::Shr, true, SCRATCH_G0, sh);
                        alu_rr(&mut self.code, Alu::And, true, SCRATCH_G0, SCRATCH_G1);
                        alu_rr(&mut self.code, Alu::And, true, RAX, SCRATCH_G1);
                        shift_imm(&mut self.code, Shift::Shl, true, RAX, sh);
                        alu_rr(&mut self.code, Alu::Or, true, RAX, SCRATCH_G0);
                    }
                    bswap(&mut self.code, true, RAX);
                } else {
                    for (mask_lo, sh) in [
                        (0x5555_5555i32, 1u8),
                        (0x3333_3333i32, 2u8),
                        (0x0F0F_0F0Fi32, 4u8),
                    ] {
                        mov_rr(&mut self.code, false, SCRATCH_G0, RAX);
                        shift_imm(&mut self.code, Shift::Shr, false, SCRATCH_G0, sh);
                        alu_ri(&mut self.code, Alu::And, false, SCRATCH_G0, mask_lo);
                        alu_ri(&mut self.code, Alu::And, false, RAX, mask_lo);
                        shift_imm(&mut self.code, Shift::Shl, false, RAX, sh);
                        alu_rr(&mut self.code, Alu::Or, false, RAX, SCRATCH_G0);
                    }
                    bswap(&mut self.code, false, RAX);
                    if bits < 32 {
                        shift_imm(&mut self.code, Shift::Shr, false, RAX, (32 - bits) as u8);
                        self.extend_abi(ty, RAX);
                    }
                }
                if rd != RAX {
                    mov_rr(&mut self.code, true, rd, RAX);
                }
            }
        }
        self.finish_gpr(m.d, dl, rd);
    }

    // ------------------------------------------------------------ Copy / Bounds / Call / Print

    fn emit_copy(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32) {
        let c = is.copies[m.n as usize];
        let total = c.size as i32;
        if total == 0 {
            return;
        }
        let (dst, dst_off) = if m.a == NONE {
            (RBP, self.place_off(c.to))
        } else {
            (self.read_gpr(is, ra, m.a, i, SCRATCH_G0), 0)
        };
        let (src, src_off) = if m.b == NONE {
            (RBP, self.place_off(c.from))
        } else {
            (self.read_gpr(is, ra, m.b, i, SCRATCH_G1), 0)
        };
        let mut done = 0i32;
        while total - done >= 16 {
            movdqu_rm(&mut self.code, SCRATCH_X1, Mem::base(src, src_off + done));
            movdqu_mr(&mut self.code, Mem::base(dst, dst_off + done), SCRATCH_X1);
            done += 16;
        }
        if total - done >= 8 {
            movsd_rm(&mut self.code, SCRATCH_X1, Mem::base(src, src_off + done));
            movsd_mr(&mut self.code, Mem::base(dst, dst_off + done), SCRATCH_X1);
            done += 8;
        }
        if total - done >= 4 {
            movss_rm(&mut self.code, SCRATCH_X1, Mem::base(src, src_off + done));
            movss_mr(&mut self.code, Mem::base(dst, dst_off + done), SCRATCH_X1);
            done += 4;
        }
        if total - done > 0 {
            if total >= 4 {
                // Non-overlapping regions: one overlapping 4-byte copy finishes the tail cleanly.
                movss_rm(&mut self.code, SCRATCH_X1, Mem::base(src, src_off + total - 4));
                movss_mr(&mut self.code, Mem::base(dst, dst_off + total - 4), SCRATCH_X1);
            } else {
                // 1..3 bytes total: pick a free temp GPR (saving RAX in XMM14 if both scratches are busy).
                let (tmp, save_rax) = if dst != SCRATCH_G0 && src != SCRATCH_G0 {
                    (SCRATCH_G0, false)
                } else if dst != SCRATCH_G1 && src != SCRATCH_G1 {
                    (SCRATCH_G1, false)
                } else {
                    (RAX, true)
                };
                if save_rax {
                    mov_xg(&mut self.code, true, SCRATCH_X0, RAX);
                }
                if total - done >= 2 {
                    movzx_rm16(&mut self.code, tmp, Mem::base(src, src_off + done));
                    mov_mr16(&mut self.code, Mem::base(dst, dst_off + done), tmp);
                    done += 2;
                }
                if total - done >= 1 {
                    movzx_rm8(&mut self.code, tmp, Mem::base(src, src_off + done));
                    mov_mr8(&mut self.code, Mem::base(dst, dst_off + done), tmp);
                }
                if save_rax {
                    mov_gx(&mut self.code, true, RAX, SCRATCH_X0);
                }
            }
        }
    }

    fn emit_bounds(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32) {
        if m.b == NONE {
            let al = ra.at(m.a, i * 2);
            if is_spill(al) {
                self.note(Ev::Use(m.a, al));
                let sm = self.spill_mem(al);
                alu_mi(&mut self.code, Alu::Cmp, true, sm, m.enc as i32);
            } else {
                let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                alu_ri(&mut self.code, Alu::Cmp, true, ra_r, m.enc as i32);
            }
        } else {
            let ra_r = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
            let bl = ra.at(m.b, i * 2);
            if is_spill(bl) {
                self.note(Ev::Use(m.b, bl));
                let sm = self.spill_mem(bl);
                alu_rm(&mut self.code, Alu::Cmp, true, ra_r, sm);
            } else {
                let rb_r = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
                alu_rr(&mut self.code, Alu::Cmp, true, ra_r, rb_r);
            }
        }
        let at = jcc_rel32(&mut self.code, Cc::AE, 0);
        let args = is.traps[m.n as usize].args.map(|a| {
            if a.v == NONE {
                (REMAT, a.c)
            } else {
                (ra.at(a.v, i * 2), is.vregs[a.v as usize].con)
            }
        });
        self.stubs.push(Stub { at, trap: m.n, args });
    }

    fn emit_call(&mut self, f: &Func, is: &Isel, ra: &Ra, m: &Mi, i: u32) {
        let c = is.calls[m.n as usize];
        let slice = &is.pool[c.at as usize..(c.at + c.len) as usize];
        let is_call_at = c.target.is_none() && c.more == 0;
        let call_slice = if is_call_at { &slice[..slice.len() - 1] } else { slice };

        // Save CallAt target function pointer before parallel moves overwrite argument registers.
        if is_call_at {
            let fn_arg = slice[slice.len() - 1];
            let (src, con) = if fn_arg.v == NONE {
                (REMAT, fn_arg.c)
            } else {
                (ra.at(fn_arg.v, i * 2), is.vregs[fn_arg.v as usize].con)
            };
            if src < SLOT {
                self.note(Ev::Use(fn_arg.v, src));
                mov_mr(&mut self.code, true, Mem::base(RBP, self.call_at_off), src as u8);
            } else if src == REMAT {
                self.make(SCRATCH_G1 as Loc, con);
                mov_mr(&mut self.code, true, Mem::base(RBP, self.call_at_off), SCRATCH_G1);
            } else {
                self.note(Ev::Use(fn_arg.v, src));
                let sm = self.spill_mem(src);
                mov_rm(&mut self.code, true, SCRATCH_G1, sm);
                mov_mr(&mut self.code, true, Mem::base(RBP, self.call_at_off), SCRATCH_G1);
            }
        }

        // Pass 1: store any 7th+ integer arguments onto `[rsp + (ni - 6) * 8]` BEFORE register moves.
        let mut ni = match c.target {
            Some(Target::Runtime(Runtime::PanicBytes)) => 4,
            _ => 0,
        };
        for &a in call_slice {
            if !a.float {
                if ni >= 6 {
                    let off = ((ni - 6) * 8) as i32;
                    let (src, con) = if a.v == NONE {
                        (REMAT, a.c)
                    } else {
                        (ra.at(a.v, i * 2), is.vregs[a.v as usize].con)
                    };
                    if src < SLOT {
                        self.note(Ev::Use(a.v, src));
                        mov_mr(&mut self.code, true, Mem::base(RSP, off), src as u8);
                    } else if src == REMAT {
                        self.make(SCRATCH_G1 as Loc, con);
                        mov_mr(&mut self.code, true, Mem::base(RSP, off), SCRATCH_G1);
                    } else {
                        self.note(Ev::Use(a.v, src));
                        let sm = self.spill_mem(src);
                        mov_rm(&mut self.code, true, SCRATCH_G1, sm);
                        mov_mr(&mut self.code, true, Mem::base(RSP, off), SCRATCH_G1);
                    }
                }
                ni += 1;
            }
        }

        // Pass 2: parallel moves for all register arguments.
        let mut n_fp = 0i32;
        c.args_for(true, &is.pool, |a, dst| {
            if a.float {
                n_fp += 1;
            }
            if dst != NONE {
                let (src, con) = if a.v == NONE {
                    (REMAT, a.c)
                } else {
                    (ra.at(a.v, i * 2), is.vregs[a.v as usize].con)
                };
                self.pend.push(Move { key: 0, src, dst, c: con });
            }
        });
        self.moves();
        c.args_for(true, &is.pool, |a, r| {
            if r != NONE {
                self.note(if a.v != NONE { Ev::Use(a.v, r) } else { Ev::UseConst(a.c, r) });
            }
        });

        match c.target {
            Some(Target::Runtime(Runtime::FormatF64 | Runtime::FormatInt)) => {
                mov_imm32(&mut self.code, false, RDX, c.more as i32);
            }
            Some(Target::Runtime(Runtime::PanicBytes)) => {
                let loc = is.traps[c.more as usize].loc;
                self.position(loc.pos);
                self.fn_line(f, loc.func);
            }
            Some(Target::Import(Import::C(_))) => {
                // Variadic C calls (`open`, `openat`, `fcntl`, `syscall`) require `al = n_fp`.
                if n_fp == 0 {
                    alu_rr(&mut self.code, Alu::Xor, false, RAX, RAX);
                } else {
                    mov_imm32(&mut self.code, false, RAX, n_fp);
                }
            }
            _ => {}
        }

        match c.target {
            Some(t @ Target::Func(_)) if c.more != 0 => {
                self.call_target(t);
                let pon_ssa::Op::Call { caller, .. } = f.node(pon_ssa::Value(c.more - 1)).op else {
                    unreachable!()
                };
                self.callers.push(Caller { at: self.here() as u32, func: caller.func, pos: caller.pos });
            }
            Some(t) => self.call_target(t),
            None if c.more != 0 => {
                let pon_ssa::Op::Atomic { op, ty, args } = f.node(pon_ssa::Value(c.more - 1)).op else {
                    unreachable!()
                };
                let order = |k| match f.args(args).get(k).map(|&v| f.node(v).op) {
                    Some(pon_ssa::Op::Const(bits)) => bits,
                    _ => 4,
                };
                atomic::emit(&mut self.code, op, ty, order(op.inputs()), order(op.inputs() + 1));
            }
            None => {
                mov_rm(&mut self.code, true, R11, Mem::base(RBP, self.call_at_off));
                call_reg(&mut self.code, R11);
            }
        }
        self.note(if c.is_light() { Ev::ClobberLight } else { Ev::Clobber });
        if m.d != NONE {
            self.note(Ev::Def(m.d, is.vregs[m.d as usize].float as Loc * FLOAT));
        }
    }

    fn emit_print(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32) {
        let p = &is.prints[m.n as usize];
        let is_fixed = p.tys.len() == 1 && p.tys[0] == Ty::F64;
        if is_fixed {
            let v = is.pool[p.at as usize].v;
            let src = ra.at(v, i * 2);
            self.pend.push(Move { key: 0, src, dst: FLOAT, c: is.vregs[v as usize].con });
            self.moves();
            self.note(Ev::Use(v, FLOAT));
            let normal_id = self.string(&p.fmt);
            let nan_id = self.string(&p.nan);
            ucomisd(&mut self.code, XMM0, XMM0);
            let is_nan = jcc_rel32(&mut self.code, Cc::P, 0);
            self.addr(RDI, normal_id);
            mov_imm32(&mut self.code, false, RAX, 1);
            let do_call = jmp_rel32(&mut self.code, 0);
            let nan_at = self.here();
            patch_rel32(&mut self.code, is_nan, nan_at);
            self.addr(RDI, nan_id);
            alu_rr(&mut self.code, Alu::Xor, false, RAX, RAX);
            let call_at = self.here();
            patch_rel32(&mut self.code, do_call, call_at);
        } else {
            // Pass 1: stack args (idx >= 5 -> `[rsp + (idx - 5) * 8]`), converting Bool to str ptr.
            for (idx, &ty) in p.tys.iter().enumerate() {
                if idx < 5 {
                    continue;
                }
                let v = is.pool[p.at as usize + idx].v;
                let r = self.read_gpr(is, ra, v, i, SCRATCH_G0);
                let val_r = if ty == Ty::Bool {
                    let t_id = self.string(b"true");
                    let f_id = self.string(b"false");
                    test_rr(&mut self.code, false, r, r);
                    self.addr(SCRATCH_G0, t_id);
                    self.addr(SCRATCH_G1, f_id);
                    cmovcc(&mut self.code, Cc::NE, true, SCRATCH_G1, SCRATCH_G0);
                    SCRATCH_G1
                } else {
                    r
                };
                mov_mr(&mut self.code, true, Mem::base(RSP, ((idx - 5) * 8) as i32), val_r);
                self.held = 0;
            }
            // Pass 2: register args (idx 0..5 -> rsi, rdx, rcx, r8, r9).
            for (idx, &_ty) in p.tys.iter().enumerate().take(5) {
                let v = is.pool[p.at as usize + idx].v;
                let src = ra.at(v, i * 2);
                let dst = INT_ARG_REGS[idx + 1];
                self.pend.push(Move { key: 0, src, dst, c: is.vregs[v as usize].con });
            }
            self.moves();
            for (idx, &ty) in p.tys.iter().enumerate().take(5) {
                let v = is.pool[p.at as usize + idx].v;
                let dst = INT_ARG_REGS[idx + 1];
                self.note(Ev::Use(v, dst));
                if ty == Ty::Bool {
                    let t_id = self.string(b"true");
                    let f_id = self.string(b"false");
                    test_rr(&mut self.code, false, dst as u8, dst as u8);
                    self.addr(SCRATCH_G0, t_id);
                    self.addr(SCRATCH_G1, f_id);
                    cmovcc(&mut self.code, Cc::NE, true, SCRATCH_G1, SCRATCH_G0);
                    mov_rr(&mut self.code, true, dst as u8, SCRATCH_G1);
                }
            }
            let fmt_id = self.string(&p.fmt);
            self.addr(RDI, fmt_id);
            alu_rr(&mut self.code, Alu::Xor, false, RAX, RAX);
        }
        self.call_target(Target::Import(Import::Printf));
        test_rr(&mut self.code, false, RAX, RAX);
        let ok = jcc_rel32(&mut self.code, Cc::NS, 0);
        self.call_target(Target::Runtime(Runtime::PrintError));
        let ok_at = self.here();
        patch_rel32(&mut self.code, ok, ok_at);
        self.note(Ev::Clobber);
    }

    // ------------------------------------------------------------ Packet / Vector (SSE2 baseline)

    /// The sum of 32 numbers of type u32, as 64 bits. Lanes of 64 bits add up `low + high * 2^32` and
    /// the high numbers alone, so that nothing has to be spread out.
    fn emit_sums(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32, at: PacketAddr) {
        const ALL: [u8; 2] = [V_ACC, V_SB];
        const HIGH: [u8; 2] = [V_REUSE, V_SC];
        for k in 0..8 {
            self.held = 0;
            let mem = self.pkt_mem(is, ra, m, i, at, 16 * k as i32);
            let new = if k < 2 { ALL[k] } else { V_TMP };
            movdqu_rm(&mut self.code, new, mem);
            if k < 2 {
                movdqa_rr(&mut self.code, HIGH[k], new);
                psrlq_imm(&mut self.code, HIGH[k], 32);
            } else {
                paddq(&mut self.code, ALL[k % 2], new);
                psrlq_imm(&mut self.code, new, 32);
                paddq(&mut self.code, HIGH[k % 2], new);
            }
        }
        paddq(&mut self.code, ALL[0], ALL[1]);
        paddq(&mut self.code, HIGH[0], HIGH[1]);
        movdqa_rr(&mut self.code, V_TMP, HIGH[0]);
        psllq_imm(&mut self.code, V_TMP, 32);
        psubq(&mut self.code, ALL[0], V_TMP);
        paddq(&mut self.code, ALL[0], HIGH[0]);
        self.vec_hsum_same(ALL[0], V_TMP, Ty::U64, false);
        let (dl, rd) = self.target_gpr(ra, m.d, i);
        mov_gx(&mut self.code, true, rd, ALL[0]);
        self.finish_gpr(m.d, dl, rd);
    }

    /// The sum of the numbers of 8, 16 or 32 bits in 64 bytes, in a wider type. What is the wrong way for the operation, signed or
    /// not, is moved by half of its range first, and the sum back afterwards.
    fn emit_narrow_sums(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32, at: PacketAddr, lane: Ty, ret_ty: Ty) {
        // The operations add up bytes and halves of 64 bits without a sign, and 16 bits with one.
        let moved = lane.is_signed() == (lane.size() != 2);
        if moved { self.vec_sign_bias(V_REUSE, lane.size()); }
        match lane.size() {
            1 => pxor(&mut self.code, V_SC, V_SC),
            // 16 times 1
            2 => { pcmpeqw(&mut self.code, V_SC, V_SC); psrlw_imm(&mut self.code, V_SC, 15); }
            _ => {}
        }
        for k in 0..4 {
            self.held = 0;
            let mem = self.pkt_mem(is, ra, m, i, at, 16 * k);
            let new = if k == 0 { V_ACC } else { V_TMP };
            movdqu_rm(&mut self.code, new, mem);
            if moved { pxor(&mut self.code, new, V_REUSE); }
            match lane.size() {
                1 => psadbw(&mut self.code, new, V_SC),
                2 => pmaddwd(&mut self.code, new, V_SC),
                // `low + high * 2^32` in one register and the high numbers alone in another one
                _ => {
                    let high = if k == 0 { V_SB } else { V_SC };
                    movdqa_rr(&mut self.code, high, new);
                    psrlq_imm(&mut self.code, high, 32);
                    if k != 0 { paddq(&mut self.code, V_SB, V_SC); }
                }
            }
            if k != 0 { if lane.size() == 4 { paddq(&mut self.code, V_ACC, V_TMP) } else { paddd(&mut self.code, V_ACC, V_TMP) } }
        }
        self.held = 0;
        let (dl, rd) = if lane.size() == 4 {
            movdqa_rr(&mut self.code, V_TMP, V_SB);
            psllq_imm(&mut self.code, V_TMP, 32);
            psubq(&mut self.code, V_ACC, V_TMP);
            paddq(&mut self.code, V_ACC, V_SB);
            // Eight times 2^31 in each lane
            psrlq_imm(&mut self.code, V_REUSE, 32);
            psllq_imm(&mut self.code, V_REUSE, 3);
            psubq(&mut self.code, V_ACC, V_REUSE);
            self.vec_hsum_same(V_ACC, V_TMP, Ty::U64, false);
            let (dl, rd) = self.target_gpr(ra, m.d, i);
            mov_gx(&mut self.code, true, rd, V_ACC);
            (dl, rd)
        } else {
            if lane.size() == 1 { pshufd(&mut self.code, V_TMP, V_ACC, 0x4E); paddd(&mut self.code, V_ACC, V_TMP); } else { self.vec_hsum_same(V_ACC, V_TMP, Ty::U32, false); }
            let (dl, rd) = self.target_gpr(ra, m.d, i);
            mov_gx(&mut self.code, false, rd, V_ACC);
            match lane {
                Ty::I8 => alu_ri(&mut self.code, Alu::Sub, false, rd, 64 << 7),
                Ty::U16 => alu_ri(&mut self.code, Alu::Add, false, rd, 32 << 15),
                _ => {}
            }
            if lane.is_signed() && ret_ty.bits() == 64 { movsxd_rr(&mut self.code, rd, rd); }
            (dl, rd)
        };
        self.finish_gpr(m.d, dl, rd);
    }

    /// How many of eight numbers of 32 bits are so: the masks of -1 are added up before the lanes are.
    fn emit_counts(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32, at: PacketAddr, op: CmpOp, lane: Ty, ret_ty: Ty) {
        let than = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
        self.vec_broadcast(V_SB, lane, than);
        let bias = !lane.is_signed() && !matches!(op, CmpOp::Eq | CmpOp::Ne);
        if bias {
            self.vec_sign_bias(V_REUSE, lane.size());
            pxor(&mut self.code, V_SB, V_REUSE);
        }
        let bytes = lane.size() == 1;
        let (eq, gt, add) = if bytes { (pcmpeqb as fn(&mut Vec<u8>, u8, u8), pcmpgtb as fn(&mut Vec<u8>, u8, u8), paddb as fn(&mut Vec<u8>, u8, u8)) } else { (pcmpeqd as _, pcmpgtd as _, paddd as _) };
        let packets = if bytes { 4 } else { 2 };
        for k in 0..packets {
            self.held = 0;
            let mem = self.pkt_mem(is, ra, m, i, at, 16 * k);
            movdqu_rm(&mut self.code, V_TMP, mem);
            if bias { pxor(&mut self.code, V_TMP, V_REUSE); }
            let mask = match op {
                CmpOp::Eq | CmpOp::Ne => { eq(&mut self.code, V_TMP, V_SB); V_TMP }
                CmpOp::Gt | CmpOp::Le => { gt(&mut self.code, V_TMP, V_SB); V_TMP }
                CmpOp::Lt | CmpOp::Ge => {
                    movdqa_rr(&mut self.code, V_SC, V_SB);
                    gt(&mut self.code, V_SC, V_TMP);
                    V_SC
                }
            };
            if k == 0 { movdqa_rr(&mut self.code, V_ACC, mask); } else { add(&mut self.code, V_ACC, mask); }
        }
        self.held = 0;
        if bytes {
            // Every byte of the sum is minus how often it was so, at most 4.
            pxor(&mut self.code, V_SC, V_SC);
            pxor(&mut self.code, V_TMP, V_TMP);
            psubb(&mut self.code, V_TMP, V_ACC);
            psadbw(&mut self.code, V_TMP, V_SC);
            pshufd(&mut self.code, V_ACC, V_TMP, 0x4E);
            paddd(&mut self.code, V_ACC, V_TMP);
        } else { self.vec_hsum_same(V_ACC, V_TMP, Ty::U32, false); }
        let (dl, rd) = self.target_gpr(ra, m.d, i);
        mov_gx(&mut self.code, false, rd, V_ACC);
        // The others are counted if it was tested the other way round.
        let other = matches!(op, CmpOp::Ne | CmpOp::Le | CmpOp::Ge);
        if bytes { if other { neg(&mut self.code, false, rd); alu_ri(&mut self.code, Alu::Add, false, rd, 64); } }
        else if other { alu_ri(&mut self.code, Alu::Add, false, rd, 8); } else { neg(&mut self.code, false, rd); }
        self.extend_abi(ret_ty, rd);
        self.finish_gpr(m.d, dl, rd);
    }

    fn emit_packet(&mut self, f: &Func, is: &Isel, ra: &Ra, m: &Mi, i: u32) {
        let addr = if m.enc == NONE {
            PacketAddr::Plain
        } else if let XOp::Sums(at) = is.x64_ops[m.enc as usize] {
            let node = f.nodes[m.n as usize];
            return match node.op {
                pon_ssa::Op::Packet { kind: pon_ssa::Packet::Count(op), lane, .. } => self.emit_counts(is, ra, m, i, at, op, lane, node.ty),
                pon_ssa::Op::Packet { lane: Ty::U32, .. } => self.emit_sums(is, ra, m, i, at),
                pon_ssa::Op::Packet { lane, .. } => self.emit_narrow_sums(is, ra, m, i, at, lane, node.ty),
                _ => unreachable!(),
            };
        } else if let XOp::Packet(p) = is.x64_ops[m.enc as usize] {
            p
        } else {
            unreachable!()
        };
        let node = f.nodes[m.n as usize];
        match node.op {
            pon_ssa::Op::Packet { kind, lane, .. } => {
                self.emit_packet_sse2(is, ra, m, i, addr, kind, lane, node.ty);
            }
            pon_ssa::Op::Vector { bytes, e, store, lane, b, c, .. } => {
                let far = [b, c].map(|v| match f.node(v).op { pon_ssa::Op::Const(k) => k as u8, _ => 0 });
                self.emit_vector_sse2(is, ra, m, i, addr, bytes, e, store, lane, node.ty, far);
            }
            _ => unreachable!(),
        }
    }

    fn pkt_mem(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32, addr: PacketAddr, extra_off: i32) -> Mem {
        match addr {
            PacketAddr::Plain => {
                let base = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                Mem::base(base, extra_off)
            }
            PacketAddr::PktSlotIdx { slot, scale, disp } => {
                let idx = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                Mem::index(RBP, idx, scale, self.slot_offs[slot as usize] + disp + extra_off)
            }
            PacketAddr::PktBaseIdx { scale, disp } => {
                let base = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let idx = self.read_gpr(is, ra, m.c, i, SCRATCH_G1);
                Mem::index(base, idx, scale, disp + extra_off)
            }
            _ => unreachable!(),
        }
    }

    /// The address of one packet, for the next instruction only.
    fn vec_mem(&mut self, is: &Isel, ra: &Ra, m: &Mi, i: u32, addr: PacketAddr, is_b: bool, extra_off: i32) -> Mem {
        self.held = 0;
        match addr {
            PacketAddr::Plain => {
                let ptr = self.read_gpr(is, ra, if is_b { m.b } else { m.a }, i, SCRATCH_G0);
                Mem::base(ptr, extra_off)
            }
            PacketAddr::VecSlotIdx { slot_a, disp_a, slot_b, disp_b, scale } => {
                let idx = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                let (slot, disp) = if is_b { (slot_b, disp_b) } else { (slot_a, disp_a) };
                Mem::index(RBP, idx, scale, self.slot_offs[slot as usize] + disp + extra_off)
            }
            PacketAddr::VecBaseIdx { disp_a, disp_b, b_is_ptr, scale } => {
                debug_assert!(!is_b || b_is_ptr);
                let base = self.read_gpr(is, ra, if is_b { m.b } else { m.a }, i, SCRATCH_G0);
                let idx = self.read_gpr(is, ra, m.c, i, SCRATCH_G1);
                let disp = if is_b { disp_b } else { disp_a };
                Mem::index(base, idx, scale, disp + extra_off)
            }
            _ => unreachable!(),
        }
    }

    fn vec_broadcast(&mut self, dst: u8, lane: Ty, src: u8) {
        match lane {
            Ty::F32 => pshufd(&mut self.code, dst, src, 0x00),
            Ty::F64 => {
                if dst != src { movaps_rr(&mut self.code, dst, src); }
                punpcklqdq(&mut self.code, dst, dst);
            }
            Ty::I64 | Ty::U64 | Ty::Usize => {
                mov_xg(&mut self.code, true, dst, src);
                punpcklqdq(&mut self.code, dst, dst);
            }
            Ty::I32 | Ty::U32 => {
                mov_xg(&mut self.code, false, dst, src);
                pshufd(&mut self.code, dst, dst, 0x00);
            }
            Ty::I16 | Ty::U16 => {
                mov_xg(&mut self.code, false, dst, src);
                pshuflw(&mut self.code, dst, dst, 0x00);
                pshufd(&mut self.code, dst, dst, 0x00);
            }
            Ty::I8 | Ty::U8 | Ty::Bool => {
                mov_xg(&mut self.code, false, dst, src);
                punpcklbw(&mut self.code, dst, dst);
                pshuflw(&mut self.code, dst, dst, 0x00);
                pshufd(&mut self.code, dst, dst, 0x00);
            }
            _ => unreachable!(),
        }
    }

    fn vec_hsum_same(&mut self, acc: u8, tmp: u8, lane: Ty, half: bool) {
        match lane.size() {
            8 => {
                if !half {
                    pshufd(&mut self.code, tmp, acc, 0x4E);
                    paddq(&mut self.code, acc, tmp);
                }
            }
            4 => {
                if !half {
                    pshufd(&mut self.code, tmp, acc, 0x4E);
                    paddd(&mut self.code, acc, tmp);
                }
                pshufd(&mut self.code, tmp, acc, 0x01);
                paddd(&mut self.code, acc, tmp);
            }
            2 => {
                if !half {
                    pshufd(&mut self.code, tmp, acc, 0x4E);
                    paddw(&mut self.code, acc, tmp);
                }
                pshufd(&mut self.code, tmp, acc, 0x01);
                paddw(&mut self.code, acc, tmp);
                movdqa_rr(&mut self.code, tmp, acc);
                psrldq(&mut self.code, tmp, 2);
                paddw(&mut self.code, acc, tmp);
            }
            1 => {
                if !half {
                    pshufd(&mut self.code, tmp, acc, 0x4E);
                    paddb(&mut self.code, acc, tmp);
                }
                pshufd(&mut self.code, tmp, acc, 0x01);
                paddb(&mut self.code, acc, tmp);
                movdqa_rr(&mut self.code, tmp, acc);
                psrldq(&mut self.code, tmp, 2);
                paddb(&mut self.code, acc, tmp);
                movdqa_rr(&mut self.code, tmp, acc);
                psrldq(&mut self.code, tmp, 1);
                paddb(&mut self.code, acc, tmp);
            }
            _ => unreachable!(),
        }
    }

    fn vec_sign_bias(&mut self, dst: u8, lane_size: u32) {
        let imm: i32 = match lane_size {
            1 => 0x8080_8080u32 as i32,
            2 => 0x8000_8000u32 as i32,
            4 => i32::MIN,
            _ => unreachable!(),
        };
        mov_imm32(&mut self.code, false, SCRATCH_G1, imm);
        mov_xg(&mut self.code, false, dst, SCRATCH_G1);
        pshufd(&mut self.code, dst, dst, 0x00);
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_packet_sse2(
        &mut self,
        is: &Isel,
        ra: &Ra,
        m: &Mi,
        i: u32,
        addr: PacketAddr,
        kind: pon_ssa::Packet,
        lane: Ty,
        ret_ty: Ty,
    ) {
        use pon_ssa::Packet::*;
        match kind {
            Copy => {
                let src = self.read_gpr(is, ra, m.b, i, SCRATCH_G0);
                movdqu_rm(&mut self.code, V_TMP, Mem::base(src, 0));
                self.held = 0;
                let dst = self.read_gpr(is, ra, m.a, i, SCRATCH_G0);
                movdqu_mr(&mut self.code, Mem::base(dst, 0), V_TMP);
            }
            Fill => {
                if lane.is_float() {
                    let val = self.read_xmm(is, ra, m.b, i, V_TMP);
                    self.vec_broadcast(V_TMP, lane, val);
                } else {
                    let val = self.read_gpr(is, ra, m.b, i, SCRATCH_G0);
                    self.vec_broadcast(V_TMP, lane, val);
                }
                self.held = 0;
                let mem = self.pkt_mem(is, ra, m, i, addr, 0);
                movdqu_mr(&mut self.code, mem, V_TMP);
            }
            Sum => {
                let mem = self.pkt_mem(is, ra, m, i, addr, 0);
                movdqu_rm(&mut self.code, V_TMP, mem);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                if lane.size() == ret_ty.size() {
                    self.vec_hsum_same(V_TMP, V_ACC, lane, false);
                    mov_gx(&mut self.code, ret_ty.bits() == 64, rd, V_TMP);
                    self.extend_abi(ret_ty, rd);
                } else {
                    match lane {
                        Ty::U8 | Ty::Bool => {
                            pxor(&mut self.code, V_ACC, V_ACC);
                            psadbw(&mut self.code, V_TMP, V_ACC);
                            pshufd(&mut self.code, V_ACC, V_TMP, 0x4E);
                            paddq(&mut self.code, V_TMP, V_ACC);
                            mov_gx(&mut self.code, ret_ty.bits() == 64, rd, V_TMP);
                            self.extend_abi(ret_ty, rd);
                        }
                        Ty::I8 => {
                            pxor(&mut self.code, V_ACC, V_ACC);
                            pcmpgtb(&mut self.code, V_ACC, V_TMP);
                            movdqa_rr(&mut self.code, V_REUSE, V_TMP);
                            punpcklbw(&mut self.code, V_TMP, V_ACC);
                            punpckhbw(&mut self.code, V_REUSE, V_ACC);
                            paddw(&mut self.code, V_TMP, V_REUSE);
                            self.vec_hsum_same(V_TMP, V_ACC, Ty::I16, false);
                            mov_gx(&mut self.code, false, rd, V_TMP);
                            movsx_rr16(&mut self.code, ret_ty.bits() == 64, rd, rd);
                            self.extend_abi(ret_ty, rd);
                        }
                        Ty::U16 => {
                            pxor(&mut self.code, V_ACC, V_ACC);
                            movdqa_rr(&mut self.code, V_REUSE, V_TMP);
                            punpcklwd(&mut self.code, V_TMP, V_ACC);
                            punpckhwd(&mut self.code, V_REUSE, V_ACC);
                            paddd(&mut self.code, V_TMP, V_REUSE);
                            self.vec_hsum_same(V_TMP, V_ACC, Ty::U32, false);
                            mov_gx(&mut self.code, false, rd, V_TMP);
                        }
                        Ty::I16 => {
                            movdqa_rr(&mut self.code, V_ACC, V_TMP);
                            psraw_imm(&mut self.code, V_ACC, 15);
                            movdqa_rr(&mut self.code, V_REUSE, V_TMP);
                            punpcklwd(&mut self.code, V_TMP, V_ACC);
                            punpckhwd(&mut self.code, V_REUSE, V_ACC);
                            paddd(&mut self.code, V_TMP, V_REUSE);
                            self.vec_hsum_same(V_TMP, V_ACC, Ty::I32, false);
                            mov_gx(&mut self.code, false, rd, V_TMP);
                            if ret_ty.bits() == 64 {
                                movsxd_rr(&mut self.code, rd, rd);
                            }
                        }
                        Ty::U32 => {
                            pxor(&mut self.code, V_ACC, V_ACC);
                            movdqa_rr(&mut self.code, V_REUSE, V_TMP);
                            punpckldq(&mut self.code, V_TMP, V_ACC);
                            punpckhdq(&mut self.code, V_REUSE, V_ACC);
                            paddq(&mut self.code, V_TMP, V_REUSE);
                            self.vec_hsum_same(V_TMP, V_ACC, Ty::U64, false);
                            mov_gx(&mut self.code, true, rd, V_TMP);
                        }
                        Ty::I32 => {
                            movdqa_rr(&mut self.code, V_ACC, V_TMP);
                            psrad_imm(&mut self.code, V_ACC, 31);
                            movdqa_rr(&mut self.code, V_REUSE, V_TMP);
                            punpckldq(&mut self.code, V_TMP, V_ACC);
                            punpckhdq(&mut self.code, V_REUSE, V_ACC);
                            paddq(&mut self.code, V_TMP, V_REUSE);
                            self.vec_hsum_same(V_TMP, V_ACC, Ty::I64, false);
                            mov_gx(&mut self.code, true, rd, V_TMP);
                        }
                        _ => unreachable!(),
                    }
                }
                self.finish_gpr(m.d, dl, rd);
            }
            Min | Max => {
                let is_min = kind == Min;
                let mem = self.pkt_mem(is, ra, m, i, addr, 0);
                movdqu_rm(&mut self.code, V_TMP, mem);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                match lane.size() {
                    1 => {
                        if lane.is_signed() {
                            self.vec_sign_bias(V_SB, 1);
                            pxor(&mut self.code, V_TMP, V_SB);
                        }
                        for sh in [8u8, 4, 2, 1] {
                            movdqa_rr(&mut self.code, V_ACC, V_TMP);
                            psrldq(&mut self.code, V_ACC, sh);
                            if is_min { pminub(&mut self.code, V_TMP, V_ACC); } else { pmaxub(&mut self.code, V_TMP, V_ACC); }
                        }
                        mov_gx(&mut self.code, false, rd, V_TMP);
                        if lane.is_signed() {
                            alu_ri(&mut self.code, Alu::Xor, false, rd, 0x80);
                        }
                        self.extend_abi(ret_ty, rd);
                    }
                    2 => {
                        if !lane.is_signed() {
                            self.vec_sign_bias(V_SB, 2);
                            pxor(&mut self.code, V_TMP, V_SB);
                        }
                        for sh in [8u8, 4, 2] {
                            movdqa_rr(&mut self.code, V_ACC, V_TMP);
                            psrldq(&mut self.code, V_ACC, sh);
                            if is_min { pminsw(&mut self.code, V_TMP, V_ACC); } else { pmaxsw(&mut self.code, V_TMP, V_ACC); }
                        }
                        mov_gx(&mut self.code, false, rd, V_TMP);
                        if !lane.is_signed() {
                            alu_ri(&mut self.code, Alu::Xor, false, rd, 0x8000);
                        }
                        self.extend_abi(ret_ty, rd);
                    }
                    4 => {
                        if !lane.is_signed() {
                            self.vec_sign_bias(V_SB, 4);
                            pxor(&mut self.code, V_TMP, V_SB);
                        }
                        for imm in [0x4Eu8, 0x01] {
                            pshufd(&mut self.code, V_ACC, V_TMP, imm);
                            if is_min {
                                movdqa_rr(&mut self.code, V_REUSE, V_TMP);
                                pcmpgtd(&mut self.code, V_REUSE, V_ACC);
                            } else {
                                movdqa_rr(&mut self.code, V_REUSE, V_ACC);
                                pcmpgtd(&mut self.code, V_REUSE, V_TMP);
                            }
                            pand(&mut self.code, V_ACC, V_REUSE);
                            pandn(&mut self.code, V_REUSE, V_TMP);
                            por(&mut self.code, V_REUSE, V_ACC);
                            movdqa_rr(&mut self.code, V_TMP, V_REUSE);
                        }
                        mov_gx(&mut self.code, false, rd, V_TMP);
                        if !lane.is_signed() {
                            alu_ri(&mut self.code, Alu::Xor, false, rd, i32::MIN);
                        }
                    }
                    8 => {
                        mov_gx(&mut self.code, true, rd, V_TMP);
                        psrldq(&mut self.code, V_TMP, 8);
                        mov_gx(&mut self.code, true, SCRATCH_G1, V_TMP);
                        alu_rr(&mut self.code, Alu::Cmp, true, SCRATCH_G1, rd);
                        let cc = match (lane.is_signed(), is_min) {
                            (true, true) => Cc::L,
                            (true, false) => Cc::G,
                            (false, true) => Cc::B,
                            (false, false) => Cc::A,
                        };
                        cmovcc(&mut self.code, cc, true, rd, SCRATCH_G1);
                    }
                    _ => unreachable!(),
                }
                self.finish_gpr(m.d, dl, rd);
            }
            Count(cmp) => {
                let mem = self.pkt_mem(is, ra, m, i, addr, 0);
                movdqu_rm(&mut self.code, V_TMP, mem);
                self.held = 0;
                let val = self.read_gpr(is, ra, m.b, i, SCRATCH_G1);
                let (dl, rd) = self.target_gpr(ra, m.d, i);
                if lane.size() == 8 {
                    let cc = cc_for(cmp, lane.is_signed());
                    if val != SCRATCH_G1 {
                        mov_rr(&mut self.code, true, SCRATCH_G1, val);
                    }
                    mov_gx(&mut self.code, true, SCRATCH_G0, V_TMP);
                    alu_rr(&mut self.code, Alu::Cmp, true, SCRATCH_G0, SCRATCH_G1);
                    setcc(&mut self.code, cc, SCRATCH_G0);
                    movzx_rr8(&mut self.code, SCRATCH_G0, SCRATCH_G0);
                    mov_xg(&mut self.code, false, V_ACC, SCRATCH_G0);
                    psrldq(&mut self.code, V_TMP, 8);
                    mov_gx(&mut self.code, true, SCRATCH_G0, V_TMP);
                    alu_rr(&mut self.code, Alu::Cmp, true, SCRATCH_G0, SCRATCH_G1);
                    setcc(&mut self.code, cc, SCRATCH_G0);
                    movzx_rr8(&mut self.code, SCRATCH_G0, SCRATCH_G0);
                    mov_gx(&mut self.code, false, SCRATCH_G1, V_ACC);
                    alu_rr(&mut self.code, Alu::Add, false, SCRATCH_G0, SCRATCH_G1);
                    if rd != SCRATCH_G0 {
                        mov_rr(&mut self.code, false, rd, SCRATCH_G0);
                    }
                    self.extend_abi(ret_ty, rd);
                    self.finish_gpr(m.d, dl, rd);
                    return;
                }
                self.vec_broadcast(V_SB, lane, val);
                let sz = lane.size();
                if !lane.is_signed() && !matches!(cmp, CmpOp::Eq | CmpOp::Ne) {
                    self.vec_sign_bias(V_REUSE, sz);
                    pxor(&mut self.code, V_TMP, V_REUSE);
                    pxor(&mut self.code, V_SB, V_REUSE);
                }
                let invert = match cmp {
                    CmpOp::Eq => {
                        match sz {
                            1 => pcmpeqb(&mut self.code, V_TMP, V_SB),
                            2 => pcmpeqw(&mut self.code, V_TMP, V_SB),
                            4 => pcmpeqd(&mut self.code, V_TMP, V_SB),
                            _ => unreachable!(),
                        }
                        false
                    }
                    CmpOp::Ne => {
                        match sz {
                            1 => pcmpeqb(&mut self.code, V_TMP, V_SB),
                            2 => pcmpeqw(&mut self.code, V_TMP, V_SB),
                            4 => pcmpeqd(&mut self.code, V_TMP, V_SB),
                            _ => unreachable!(),
                        }
                        true
                    }
                    CmpOp::Gt | CmpOp::Le => {
                        match sz {
                            1 => pcmpgtb(&mut self.code, V_TMP, V_SB),
                            2 => pcmpgtw(&mut self.code, V_TMP, V_SB),
                            4 => pcmpgtd(&mut self.code, V_TMP, V_SB),
                            _ => unreachable!(),
                        }
                        cmp == CmpOp::Le
                    }
                    CmpOp::Lt | CmpOp::Ge => {
                        match sz {
                            1 => pcmpgtb(&mut self.code, V_SB, V_TMP),
                            2 => pcmpgtw(&mut self.code, V_SB, V_TMP),
                            4 => pcmpgtd(&mut self.code, V_SB, V_TMP),
                            _ => unreachable!(),
                        }
                        movdqa_rr(&mut self.code, V_TMP, V_SB);
                        cmp == CmpOp::Ge
                    }
                };
                if invert {
                    pcmpeqd(&mut self.code, V_ACC, V_ACC);
                    pxor(&mut self.code, V_TMP, V_ACC);
                }
                match sz {
                    1 => {
                        pxor(&mut self.code, V_ACC, V_ACC);
                        psubb(&mut self.code, V_ACC, V_TMP);
                        pxor(&mut self.code, V_REUSE, V_REUSE);
                        psadbw(&mut self.code, V_ACC, V_REUSE);
                        pshufd(&mut self.code, V_TMP, V_ACC, 0x4E);
                        paddq(&mut self.code, V_ACC, V_TMP);
                        mov_gx(&mut self.code, ret_ty.bits() == 64, rd, V_ACC);
                    }
                    2 => {
                        pxor(&mut self.code, V_ACC, V_ACC);
                        psubw(&mut self.code, V_ACC, V_TMP);
                        self.vec_hsum_same(V_ACC, V_TMP, Ty::U16, false);
                        mov_gx(&mut self.code, false, rd, V_ACC);
                        movzx_rr16(&mut self.code, rd, rd);
                    }
                    4 => {
                        // Sum the -1 / 0 lane masks directly and negate once in GPR.
                        self.vec_hsum_same(V_TMP, V_ACC, Ty::U32, false);
                        mov_gx(&mut self.code, false, rd, V_TMP);
                        neg(&mut self.code, false, rd);
                    }
                    _ => unreachable!(),
                }
                self.extend_abi(ret_ty, rd);
                self.finish_gpr(m.d, dl, rd);
            }
        }
    }

    fn vec_lane_bin(&mut self, tok: Lane, lane: Ty, dst: u8, src: u8, scratch: u8) {
        if lane.is_float() {
            let single = lane == Ty::F32;
            let fop = match tok {
                Lane::Add => FpOp::Add,
                Lane::Sub => FpOp::Sub,
                Lane::Mul => FpOp::Mul,
                Lane::Div => FpOp::Div,
                _ => unreachable!(),
            };
            fp_vec_rr(&mut self.code, fop, single, dst, src);
            return;
        }
        match tok {
            Lane::Add => match lane.size() {
                1 => paddb(&mut self.code, dst, src),
                2 => paddw(&mut self.code, dst, src),
                4 => paddd(&mut self.code, dst, src),
                8 => paddq(&mut self.code, dst, src),
                _ => unreachable!(),
            },
            Lane::Sub => match lane.size() {
                1 => psubb(&mut self.code, dst, src),
                2 => psubw(&mut self.code, dst, src),
                4 => psubd(&mut self.code, dst, src),
                8 => psubq(&mut self.code, dst, src),
                _ => unreachable!(),
            },
            Lane::And => pand(&mut self.code, dst, src),
            Lane::Or => por(&mut self.code, dst, src),
            Lane::Xor => pxor(&mut self.code, dst, src),
            Lane::Mul => match lane.size() {
                2 => pmullw(&mut self.code, dst, src),
                4 => {
                    // SSE2 4x32-bit low multiply using `pmuludq` + `shufps` + `punpckldq`.
                    movdqa_rr(&mut self.code, V_TMP, dst);
                    pmuludq(&mut self.code, dst, src);
                    psrldq(&mut self.code, V_TMP, 4);
                    if src != scratch {
                        movdqa_rr(&mut self.code, scratch, src);
                    }
                    psrldq(&mut self.code, scratch, 4);
                    pmuludq(&mut self.code, V_TMP, scratch);
                    shufps(&mut self.code, dst, dst, 0x08);
                    shufps(&mut self.code, V_TMP, V_TMP, 0x08);
                    punpckldq(&mut self.code, dst, V_TMP);
                }
                1 => {
                    // SSE2 16x8-bit multiply via even/odd 16-bit `pmullw`.
                    movdqa_rr(&mut self.code, V_TMP, dst);
                    pmullw(&mut self.code, V_TMP, src);
                    psllw_imm(&mut self.code, V_TMP, 8);
                    psrlw_imm(&mut self.code, V_TMP, 8);
                    psrlw_imm(&mut self.code, dst, 8);
                    if src != scratch {
                        movdqa_rr(&mut self.code, scratch, src);
                    }
                    psrlw_imm(&mut self.code, scratch, 8);
                    pmullw(&mut self.code, dst, scratch);
                    psllw_imm(&mut self.code, dst, 8);
                    por(&mut self.code, dst, V_TMP);
                }
                _ => unreachable!("64-bit integer vector Mul rejected by Expr::valid"),
            },
            _ => unreachable!(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_vector_sse2(
        &mut self,
        is: &Isel,
        ra: &Ra,
        m: &Mi,
        i: u32,
        addr: PacketAddr,
        bytes: u8,
        e: pon_ssa::Expr,
        store: bool,
        lane: Ty,
        ret_ty: Ty,
        far: [u8; 2],
    ) {
        let float = lane.is_float();
        let sz = lane.size() as i32;
        let half = bytes == 8;
        let packets = bytes.div_ceil(16) as i32;

        // Pre-broadcast scalar inputs once before the packet loop.
        for (tok, v, dst) in [(Lane::ScalarB, m.b, V_SB), (Lane::ScalarC, m.c, V_SC)] {
            if !e.spreads(tok) {
                continue;
            }
            if float {
                let r = self.read_xmm(is, ra, v, i, V_TMP);
                self.vec_broadcast(dst, lane, r);
            } else {
                let r = self.read_gpr(is, ra, v, i, SCRATCH_G0);
                self.vec_broadcast(dst, lane, r);
            }
            self.held = 0;
        }

        // `Index` is always 64-bit `Usize` (`[c, c + 1]`, advancing by `[2, 2]` each packet).
        let has_index = e.0.contains(&Lane::Index);
        if has_index {
            let rc = self.read_gpr(is, ra, m.c, i, SCRATCH_G0);
            mov_xg(&mut self.code, true, V_SC, rc);
            lea(&mut self.code, true, SCRATCH_G1, Mem::base(rc, 1));
            mov_xg(&mut self.code, true, V_TMP, SCRATCH_G1);
            punpcklqdq(&mut self.code, V_SC, V_TMP);
            self.held = 0;
        }

        let reuse = e.0.iter().filter(|&&x| x == Lane::A).count() > 1;
        for k in 0..packets {
            let base_off = k * 16;
            if reuse {
                let mem = self.vec_mem(is, ra, m, i, addr, false, base_off);
                if half { movsd_rm(&mut self.code, V_REUSE, mem); } else { movdqu_rm(&mut self.code, V_REUSE, mem); }
            }
            let mut stack = [0u8; 4];
            let mut top = 0usize;
            for (at, tok) in e.0.into_iter().enumerate() {
                let r = match tok {
                    Lane::End => break,
                    Lane::ScalarB => V_SB,
                    Lane::ScalarC | Lane::Index => V_SC,
                    Lane::A if reuse => V_REUSE,
                    Lane::A | Lane::B | Lane::C | Lane::Next | Lane::Skip => {
                        let shift = match tok { Lane::Next => 1, Lane::Skip => 2, _ => 0 };
                        let off = base_off + shift * sz;
                        let mem = match tok {
                            Lane::C => {
                                self.held = 0;
                                let ptr = self.read_gpr(is, ra, m.c, i, SCRATCH_G0);
                                Mem::base(ptr, off)
                            }
                            Lane::B => self.vec_mem(is, ra, m, i, addr, true, off),
                            _ => self.vec_mem(is, ra, m, i, addr, false, off),
                        };
                        let d = V_STK[top];
                        if half { movsd_rm(&mut self.code, d, mem); } else { movdqu_rm(&mut self.code, d, mem); }
                        d
                    }
                    _ => {
                        top -= 2;
                        let dst = V_STK[top];
                        let lhs = stack[top];
                        let rhs = stack[top + 1];
                        if lhs != dst {
                            movdqa_rr(&mut self.code, dst, lhs);
                        }
                        if matches!(tok, Lane::Shl | Lane::Shr) {
                            let by = far[(e.0[at - 1] == Lane::ScalarC) as usize];
                            let shift = match (tok, lane.size(), lane.is_signed()) {
                                (Lane::Shl, 2, _) => psllw_imm, (Lane::Shl, 4, _) => pslld_imm, (Lane::Shl, 8, _) => psllq_imm,
                                (_, 2, false) => psrlw_imm, (_, 4, false) => psrld_imm, (_, 8, false) => psrlq_imm,
                                (_, 2, true) => psraw_imm, (_, 4, true) => psrad_imm,
                                _ => unreachable!("rejected by Expr::valid"),
                            };
                            shift(&mut self.code, dst, by);
                        } else {
                            self.vec_lane_bin(tok, lane, dst, rhs, V_STK[top + 1]);
                        }
                        dst
                    }
                };
                stack[top] = r;
                top += 1;
            }
            let res = stack[0];
            if store {
                let mem = self.vec_mem(is, ra, m, i, addr, false, base_off);
                if half { movsd_mr(&mut self.code, mem, res); } else { movdqu_mr(&mut self.code, mem, res); }
            } else if k == 0 {
                movdqa_rr(&mut self.code, V_ACC, res);
            } else {
                self.vec_lane_bin(Lane::Add, lane, V_ACC, res, V_STK[1]);
            }
            if has_index && k + 1 < packets {
                mov_imm32(&mut self.code, false, SCRATCH_G1, 2);
                mov_xg(&mut self.code, true, V_TMP, SCRATCH_G1);
                punpcklqdq(&mut self.code, V_TMP, V_TMP);
                paddq(&mut self.code, V_SC, V_TMP);
            }
        }

        if !store {
            let (dl, rd) = self.target_gpr(ra, m.d, i);
            self.vec_hsum_same(V_ACC, V_TMP, lane, half);
            mov_gx(&mut self.code, lane.bits() == 64, rd, V_ACC);
            self.extend_abi(ret_ty, rd);
            self.finish_gpr(m.d, dl, rd);
        }
    }

    // ------------------------------------------------------------ Panics & stubs

    fn panic_at(&mut self, pos: Pos, func: SymId, bounds: bool) {
        self.position(pos);
        let at = jmp_rel32(&mut self.code, 0);
        self.panics.push(Tail { at, func, bounds });
    }

    fn position(&mut self, pos: Pos) {
        if pos == Pos::CALLER {
            mov_rm(&mut self.code, true, R10, Mem::base(RBP, 8));
            mov_rm(&mut self.code, true, R11, Mem::base(RBP, 0));
            self.call_target(Target::Runtime(Runtime::FindCaller));
        } else {
            mov_imm32(&mut self.code, false, RSI, pos.line as i32);
            mov_imm32(&mut self.code, false, RDX, pos.col as i32);
        }
    }

    fn fn_line(&mut self, f: &Func, func: SymId) {
        let target = if func == f.sym { Target::FnLine } else { Target::FnLineOf(func) };
        self.addr(RCX, target);
    }

    fn bounds_args(&mut self, args: [(Loc, Con); 2]) {
        // PanicBounds expects `rdi = index`, `r8 = len`.
        for ((src, c), dst) in args.into_iter().zip([RDI as Loc, R8 as Loc]) {
            self.pend.push(Move { key: 0, src, dst, c });
        }
        let trace = self.trace.take();
        self.moves();
        self.trace = trace;
    }

    fn trap_stubs(&mut self, f: &Func, is: &Isel) {
        let mut made: Vec<usize> = vec![usize::MAX; is.traps.len()];
        let stubs = std::mem::take(&mut self.stubs);
        for s in &stubs {
            let Trap { kind, loc, .. } = is.traps[s.trap as usize];
            if made[s.trap as usize] == usize::MAX {
                made[s.trap as usize] = self.here();
                if kind == T_BOUNDS {
                    self.bounds_args(s.args);
                } else {
                    mov_imm32(&mut self.code, false, RDI, kind as i32);
                }
                self.panic_at(loc.pos, loc.func, kind == T_BOUNDS);
            }
            patch_rel32(&mut self.code, s.at, made[s.trap as usize]);
        }
        let mut seen = Vec::new();
        for p in &self.panics {
            if !seen.contains(&p.func) {
                seen.push(p.func);
            }
        }
        self.panics.sort_by_key(|p| {
            (p.func != f.sym, seen.iter().position(|&s| s == p.func).unwrap(), p.bounds)
        });
        let mut i = 0;
        while i < self.panics.len() {
            let Tail { func, bounds, .. } = self.panics[i];
            let same = |p: &Tail| (p.func, p.bounds) == (func, bounds);
            let tail = self.here();
            while i < self.panics.len() && same(&self.panics[i]) {
                patch_rel32(&mut self.code, self.panics[i].at, tail);
                i += 1;
            }
            self.fn_line(f, func);
            self.call_target(Target::Runtime(if bounds { Runtime::PanicBounds } else { Runtime::Panic }));
            ud2(&mut self.code);
        }
    }
}

pub fn ty_from_u32(v: u32) -> Ty {
    match v {
        x if x == Ty::Unit as u32 => Ty::Unit,
        x if x == Ty::Bool as u32 => Ty::Bool,
        x if x == Ty::I8 as u32 => Ty::I8,
        x if x == Ty::I16 as u32 => Ty::I16,
        x if x == Ty::I32 as u32 => Ty::I32,
        x if x == Ty::I64 as u32 => Ty::I64,
        x if x == Ty::U8 as u32 => Ty::U8,
        x if x == Ty::U16 as u32 => Ty::U16,
        x if x == Ty::U32 as u32 => Ty::U32,
        x if x == Ty::U64 as u32 => Ty::U64,
        x if x == Ty::Usize as u32 => Ty::Usize,
        x if x == Ty::F32 as u32 => Ty::F32,
        x if x == Ty::F64 as u32 => Ty::F64,
        x if x == Ty::F32x2 as u32 => Ty::F32x2,
        x if x == Ty::F32x4 as u32 => Ty::F32x4,
        x if x == Ty::F64x2 as u32 => Ty::F64x2,
        _ => unreachable!("invalid Ty discriminant {v}"),
    }
}
