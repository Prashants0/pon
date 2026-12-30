//! One walk over the dominator tree: constant folding, algebraic
//! simplification, copy propagation, value numbering, facts implied by
//! dominating branches, integer ranges that remove checks, and reuse of what
//! was read from memory or written to it.
//!
//! Everything known about a value (its range, and which computations are
//! available) and about memory (what was written lately) holds from a point to the end of the subtree the walk is in, and
//! is undone when the walk leaves it. Afterwards all constants are in the
//! entry block, once each.
//!
//! F64 has rules of its own, in `decimal` and `compare_decimals`: ranges and
//! orders say nothing about it, because of NaN and the two zeros.
use crate::cfg::*;
use crate::mem::{self, Base, Index, Lent, Place, Slots, Write, Writes};
use pon_ir::{BinOp, BitOp, CmpOp, FloatOp, SlotId, SymId, Ty};
use pon_ssa::interp::{self, mask, wide};
use pon_ssa::{Args, Edge, Func, Loc, Node, Op, Term, Value};
use std::cell::Cell;

#[derive(Default)]
struct WalkBuf {
    rep: Vec<Value>,
    undo: Vec<(Value, Range)>,
    heads: Vec<u32>,
    entries: Vec<Entry>,
    const_heads: Vec<u32>,
    const_next: Vec<u32>,
    stack: Vec<(Mark, u32)>,
    cur: Vec<Value>,
    compared: Vec<bool>,
    home: Vec<(u32, u32)>,
    base: Vec<u32>,
    incoming: Vec<Incoming>,
    live: Vec<bool>,
    above: Vec<(Value, Value, bool, u32)>,
    above_heads: Vec<u32>,
}

thread_local! {
    static WALK_BUF: Cell<Option<Box<WalkBuf>>> = const { Cell::new(None) };
}

/// Mathematical values a value may have, both ends included.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Range { pub lo: i128, pub hi: i128 }
impl Range {
    pub fn of(ty: Ty) -> Range {
        match ty {
            Ty::I32 => Range { lo: i32::MIN as i128, hi: i32::MAX as i128 },
            Ty::I64 => Range { lo: i64::MIN as i128, hi: i64::MAX as i128 },
            Ty::U32 => Range { lo: 0, hi: u32::MAX as i128 },
            Ty::I8 | Ty::U8 | Ty::I16 | Ty::U16 => { let (lo, hi) = pon_ssa::interp::limits(ty); Range { lo, hi } }
            Ty::Unit | Ty::Bool => Range { lo: 0, hi: 1 },
            // Meaningless for floats: nothing may be concluded from it.
            Ty::F32 | Ty::F64 | Ty::F32x2 | Ty::F32x4 | Ty::F64x2 => Range { lo: i128::MIN, hi: i128::MAX },
            Ty::U64 | Ty::Usize => Range { lo: 0, hi: u64::MAX as i128 },
        }
    }
    pub fn initial(n: &Node) -> Range {
        match n.op { Op::Const(c) if !n.ty.is_float() => Range::one(wide(n.ty, c)), Op::SlotAddr(_) => Range::PLACE, _ => Range::of(n.ty) }
    }
    /// If the numbers are small enough to calculate with.
    pub fn small(self) -> Option<(i64, i64)> {
        const MOST: i128 = 1 << 40;
        (self.lo >= -MOST && self.hi <= MOST).then_some((self.lo as i64, self.hi as i64))
    }
    fn one(v: i128) -> Range { Range { lo: v, hi: v } }
    /// What an address or a length may be: `Cast` from Usize to Usize says that a number is one.
    pub const PLACE: Range = Range { lo: 0, hi: i64::MAX as i128 };
    fn is_one(self) -> bool { self.lo == self.hi }
    pub fn within(self, o: Range) -> bool { self.lo >= o.lo && self.hi <= o.hi }
    fn join(self, o: Range) -> Range { Range { lo: self.lo.min(o.lo), hi: self.hi.max(o.hi) } }
    fn meet(self, o: Range) -> Range { Range { lo: self.lo.max(o.lo), hi: self.hi.min(o.hi) } }
}
/// What `op` gives before wrapping, if that can be said cheaply.
fn exact(op: BinOp, a: Range, b: Range) -> Option<Range> {
    Some(match op {
        BinOp::Add => Range { lo: a.lo + b.lo, hi: a.hi + b.hi },
        BinOp::Sub => Range { lo: a.lo - b.hi, hi: a.hi - b.lo },
        BinOp::Mul => {
            let c = [a.lo.checked_mul(b.lo)?, a.lo.checked_mul(b.hi)?, a.hi.checked_mul(b.lo)?, a.hi.checked_mul(b.hi)?];
            Range { lo: *c.iter().min()?, hi: *c.iter().max()? }
        }
        _ => return None,
    })
}

/// The range of an operation's result, from the ranges of its operands.
fn transfer(op: Op, ty: Ty, r: impl Fn(Value) -> Range, op_of: impl Fn(Value) -> Op) -> Range {
    let all = Range::of(ty);
    if ty.is_float() { return all }
    let bits = ty.bits() as i128;
    match op {
        Op::Bin { op: BinOp::Div, a, b, .. } | Op::DivUnchecked { a, b } => {
            let (a, b) = (r(a), r(b));
            if a.lo >= 0 && b.lo >= 0 { Range { lo: a.lo / b.hi.max(1), hi: a.hi / b.lo.max(1) } }
            else if b.lo > 0 { Range { lo: (a.lo / b.lo).min(a.lo / b.hi), hi: (a.hi / b.lo).max(a.hi / b.hi) } }
            else { let m = a.lo.abs().max(a.hi.abs()); Range { lo: -m, hi: m } }
        }
        Op::Bin { op: BinOp::Rem, a, b, .. } | Op::RemUnchecked { a, b } => {
            let (a, b) = (r(a), r(b));
            let m = (b.lo.abs().max(b.hi.abs()) - 1).max(0);
            Range { lo: a.lo.max(-m).min(0), hi: a.hi.min(m).max(0) }
        }
        Op::Bin { op: op @ (BinOp::Add | BinOp::Sub | BinOp::Mul), a, b, trap, .. } => {
            let (ra, rb) = (r(a), r(b));
            match exact(op, ra, rb) {
                Some(x) if trap || x.within(all) => x,
                _ => all,
            }
        }
        Op::Bin { op: BinOp::And, a, b, .. } => {
            let (a, b) = (r(a), r(b));
            match (a.lo >= 0, b.lo >= 0) {
                (true, true) => Range { lo: 0, hi: a.hi.min(b.hi) },
                (true, false) => Range { lo: 0, hi: a.hi },
                (false, true) => Range { lo: 0, hi: b.hi },
                _ => all,
            }
        }
        Op::Bin { op: op @ (BinOp::Or | BinOp::Xor), a, b, .. } => {
            let (a, b) = (r(a), r(b));
            if a.lo < 0 || b.lo < 0 { all } else {
                let top = 128 - (a.hi | b.hi).leading_zeros();
                Range { lo: if op == BinOp::Or { a.lo.max(b.lo) } else { 0 }, hi: (1 << top) - 1 }
            }
        }
        Op::Bin { op: op @ (BinOp::Shl | BinOp::Shr), a, b, trap, .. } => {
            let (a, mut s) = (r(a), r(b));
            if s.hi >= bits { s = if trap && s.lo < bits { Range { lo: s.lo, hi: bits - 1 } } else { Range { lo: 0, hi: bits - 1 } } }
            if op == BinOp::Shr {
                let by = |v: i128, far: bool| if (v < 0) == far { v >> s.lo } else { v >> s.hi };
                Range { lo: by(a.lo, true), hi: by(a.hi, false) }
            } else if a.lo >= 0 && a.hi << s.hi <= all.hi { Range { lo: a.lo << s.lo, hi: a.hi << s.hi } } else { all }
        }
        Op::Not(a) if ty.is_signed() => Range { lo: -r(a).hi - 1, hi: -r(a).lo - 1 },
        Op::Not(a) => Range { lo: all.hi - r(a).hi, hi: all.hi - r(a).lo },
        Op::Neg { a, trap, .. } => {
            let x = Range { lo: -r(a).hi, hi: -r(a).lo };
            if trap || x.within(all) { x } else { all }
        }
        Op::Cast(a) => if r(a).within(all) { r(a) } else { all },
        Op::Select { cond, a, b } => {
            let mut x = r(a).join(r(b));
            if let Op::Cmp { op, a: c, b: d } = op_of(cond) {
                // Minimum and maximum.
                let least = match op { CmpOp::Lt | CmpOp::Le => Some((c, d)), CmpOp::Gt | CmpOp::Ge => Some((d, c)), _ => None };
                if least == Some((a, b)) { x.hi = r(a).hi.min(r(b).hi) }
                if least == Some((b, a)) { x.lo = r(a).lo.max(r(b).lo) }
            }
            x
        }
        // Never 0, and the places after it do not wrap around: no system gives programs addresses this high.
        Op::SlotAddr(_) | Op::StrAddr(_) | Op::TableAddr(_) | Op::FnAddr(_) => Range { lo: 1, hi: 1 << 56 },
        Op::MulHi { a, b } => match exact(BinOp::Mul, r(a), r(b)) { Some(x) => Range { lo: x.lo >> bits, hi: x.hi >> bits }, None => all },
        Op::Bit { op: BitOp::LeadingZeros | BitOp::TrailingZeros | BitOp::CountOnes, .. } => Range { lo: 0, hi: 64 },
        _ => all,
    }
}

/// `log` is where in `Memory::log` a load was done.
struct Entry { v: Value, bucket: u32, next: u32, log: u32 }

/// What was written: a value, or the bytes at an address.
#[derive(Clone, Copy)]
enum Source { Unknown, Value(Value), Copy { from: Value, align: u32 } }

/// Memory on the way from the entry to where the walk is.
struct Memory {
    slots: Slots,
    /// What may be written between a block's dominator and the block.
    between: Vec<Writes>,
    /// Every write that the walk passed, or passed by at a join.
    log: Vec<(Write, Source)>,
}
/// Writes to go back over in search of the one that matters.
const MAX_LOG: usize = 64;

/// Lengths of the walk's lists, to return to.
#[derive(Clone, Copy)]
struct Mark { undo: usize, entries: usize, above: usize, log: usize }

/// Arguments seen so far for a block parameter.
#[derive(Clone, Copy)]
struct Incoming { range: Option<Range>, same: Option<Value>, mixed: bool }

/// What a value may be at the end of a loop's turn.
#[derive(Clone, Copy)]
struct Step {
    /// The loop parameter plus something in this range,
    net: Option<Range>,
    /// or something in this range.
    other: Option<Range>,
    /// Extremes at every step that could wrap.
    wrap: Option<Range>,
}

struct Walk<'f> {
    f: &'f mut Func,
    lent: &'f [Lent],
    /// The slots whose addresses calls are given, once that was asked for.
    given: Option<Vec<bool>>,
    use_ranges: bool,
    rep: Vec<Value>,
    range: Vec<Range>,
    undo: Vec<(Value, Range)>,
    /// Hash table of available computations. Newest first in each bucket.
    heads: Vec<u32>,
    entries: Vec<Entry>,
    const_heads: Vec<u32>,
    const_next: Vec<u32>,
    consts: Vec<Value>,
    /// Block being built.
    cur: Vec<Value>,
    at: usize,
    /// The state in which a panic of the block at hand leaves, if it has a Landing.
    pad: Option<Mark>,
    /// Appears in a comparison whose result is known somewhere.
    compared: Vec<bool>,
    preds: Preds,
    dom: Dom,
    /// Block a parameter belongs to, and its index there. For other values,
    /// (NONE, 1) once the walk has passed the definition.
    home: Vec<(u32, u32)>,
    base: Vec<u32>,
    incoming: Vec<Incoming>,
    live: Vec<bool>,
    /// None if nothing is read, or not to be looked at.
    mem: Option<Memory>,
    /// Known upper bounds of values, for checks of indexes: (value, bound, less
    /// and not equal, the entry before this one of the same value).
    above: Vec<(Value, Value, bool, u32)>,
    above_heads: Vec<u32>,
    bounds: bool,
}

pub fn invert(op: CmpOp) -> CmpOp {
    match op { CmpOp::Eq => CmpOp::Ne, CmpOp::Ne => CmpOp::Eq, CmpOp::Lt => CmpOp::Ge, CmpOp::Ge => CmpOp::Lt, CmpOp::Le => CmpOp::Gt, CmpOp::Gt => CmpOp::Le }
}
/// The sign of an integer comparison, (x > y) - (x < y).
pub fn ordering(f: &Func, v: Value) -> Option<(Value, Value, Value)> {
    let Op::Bin { op: BinOp::Sub, a, b, .. } = f.node(v).op else { return None };
    let (Op::Cast(gt), Op::Cast(lt)) = (f.node(a).op, f.node(b).op) else { return None };
    let Op::Cmp { op: CmpOp::Lt, a: x, b: y } = f.node(lt).op else { return None };
    (f.ty(x).is_int() && f.node(gt).op == Op::Cmp { op: CmpOp::Lt, a: y, b: x }).then_some((x, y, gt))
}

fn swap(op: CmpOp) -> CmpOp {
    match op { CmpOp::Lt => CmpOp::Gt, CmpOp::Gt => CmpOp::Lt, CmpOp::Le => CmpOp::Ge, CmpOp::Ge => CmpOp::Le, o => o }
}
/// Orders that satisfy a comparison: 1 less, 2 equal, 4 greater.
fn orders(op: CmpOp) -> u8 {
    match op { CmpOp::Lt => 1, CmpOp::Le => 3, CmpOp::Eq => 2, CmpOp::Ne => 5, CmpOp::Ge => 6, CmpOp::Gt => 4 }
}
fn decide(op: CmpOp, a: Range, b: Range) -> Option<bool> {
    let mut possible = 0;
    if a.lo < b.hi { possible |= 1 }
    if a.lo <= b.hi && b.lo <= a.hi { possible |= 2 }
    if a.hi > b.lo { possible |= 4 }
    settle(op, possible)
}
fn settle(op: CmpOp, possible: u8) -> Option<bool> {
    if possible & !orders(op) == 0 { Some(true) } else if possible & orders(op) == 0 { Some(false) } else { None }
}

const FREE: Loc = Loc { func: pon_ir::SymId(u32::MAX), pos: pon_ir::Pos { line: 0, col: 0 } };
/// An operation that never panics, so its location does not matter.
pub fn plain(op: BinOp, a: Value, b: Value) -> Op { Op::Bin { op, a, b, trap: false, loc: FREE } }

/// What each operation says about its result whatever surrounds it. This is
/// all that is known when a loop's parameters are looked at before its body.
fn first_ranges(f: &Func, use_ranges: bool) -> Vec<Range> {
    let mut range: Vec<Range> = f.nodes.iter().map(Range::initial).collect();
    if !use_ranges { return range }
    for (i, n) in f.nodes.iter().enumerate() {
        if !n.ty.is_float() && matches!(n.op, Op::Cast(_) | Op::Bin { op: BinOp::And | BinOp::Rem | BinOp::Shr | BinOp::Div, .. } | Op::DivUnchecked { .. } | Op::RemUnchecked { .. } | Op::Select { .. }) {
            range[i] = transfer(n.op, n.ty, |v| range[v.0 as usize], |v| f.node(v).op).meet(range[i]);
            if marked(f, n.op, n.ty).is_some() { range[i] = range[i].meet(Range::PLACE) }
        }
    }
    range
}

/// If this only says that a value is an address or a length: that value.
pub fn marked(f: &Func, op: Op, ty: Ty) -> Option<Value> { if ty == Ty::Usize && let Op::Cast(a) = op && f.ty(a) == ty { Some(a) } else { None } }

/// Returns the range of each value where it is defined, for later passes.
pub fn walk(f: &mut Func, lent: &[Lent], use_ranges: bool, use_memory: bool) -> Vec<Range> {
    let n = f.blocks.len();
    let preds = Preds::new(f);
    let dom = Dom::new(n, &preds);
    let size = f.nodes.len();
    let buckets = (size * 2).next_power_of_two().max(64);
    let mut buf = WALK_BUF.take().unwrap_or_default();
    buf.home.clear();
    buf.home.resize(size, (NONE, 0));
    buf.base.clear();
    buf.base.reserve(n);
    let mut total = 0;
    for (b, bl) in f.blocks.iter().enumerate() {
        buf.base.push(total);
        for (i, p) in bl.params.iter().enumerate() { buf.home[p.0 as usize] = (b as u32, i as u32) }
        total += bl.params.len() as u32;
    }
    let (mut reads, mut bounds) = (false, false);
    for v in f.blocks.iter().flat_map(|b| &b.nodes) { match f.node(*v).op { Op::Load { .. } | Op::Copy { .. } => reads = true, Op::Bounds { .. } => bounds = true, _ => {} } }
    let mem = (reads && use_memory).then(|| {
        let slots = Slots::all(f, lent);
        let own = mem::blocks(f, &slots, lent, |_| None);
        Memory { between: mem::between(&slots, &preds, &dom, &own), slots, log: vec![] }
    });
    buf.rep.clear();
    buf.rep.extend((0..size as u32).map(Value));
    buf.undo.clear();
    buf.heads.clear();
    buf.heads.resize(buckets, NONE);
    buf.entries.clear();
    buf.const_heads.clear();
    buf.const_heads.resize(64.max(buckets / 8), NONE);
    buf.const_next.clear();
    buf.cur.clear();
    buf.compared.clear();
    buf.compared.resize(size, false);
    buf.incoming.clear();
    buf.incoming.resize(total as usize, Incoming { range: None, same: None, mixed: false });
    buf.live.clear();
    buf.live.resize(n, false);
    buf.above.clear();
    buf.above_heads.clear();
    if bounds { buf.above_heads.resize(size, NONE); }
    let mut w = Walk {
        lent, given: None, use_ranges, rep: std::mem::take(&mut buf.rep), range: first_ranges(f, use_ranges),
        undo: std::mem::take(&mut buf.undo), heads: std::mem::take(&mut buf.heads),
        entries: std::mem::take(&mut buf.entries),
        const_heads: std::mem::take(&mut buf.const_heads), const_next: std::mem::take(&mut buf.const_next),
        consts: vec![], cur: std::mem::take(&mut buf.cur), at: 0, pad: None,
        compared: std::mem::take(&mut buf.compared), preds, dom,
        home: std::mem::take(&mut buf.home), base: std::mem::take(&mut buf.base),
        incoming: std::mem::take(&mut buf.incoming), live: std::mem::take(&mut buf.live),
        mem, above: std::mem::take(&mut buf.above), above_heads: std::mem::take(&mut buf.above_heads),
        bounds, f,
    };
    let folded = w.run(&mut buf.stack);
    let Walk {
        range, mut consts, rep, undo, heads, entries, const_heads, const_next,
        cur, compared, home, base, incoming, live, above, above_heads, ..
    } = w;
    buf.rep = rep; buf.undo = undo; buf.heads = heads; buf.entries = entries;
    buf.const_heads = const_heads; buf.const_next = const_next; buf.cur = cur;
    buf.compared = compared; buf.home = home; buf.base = base; buf.incoming = incoming;
    buf.live = live; buf.above = above; buf.above_heads = above_heads;
    WALK_BUF.set(Some(buf));
    consts.append(&mut f.blocks[0].nodes);
    f.blocks[0].nodes = consts;
    // Only now, because edges are named by their side during the walk.
    for b in &mut f.blocks {
        while let Term::Branch { cond, then, els } = &mut b.term {
            let Op::Not(a) = f.nodes[cond.0 as usize].op else { break };
            *cond = a;
            std::mem::swap(then, els);
        }
    }
    if folded { reorder(f) }
    range
}

impl Walk<'_> {
    // -------------------------------------------- The walk

    fn run(&mut self, stack: &mut Vec<(Mark, u32)>) -> bool {
        self.live[0] = true;
        let mut folded = false;
        // Open blocks: (state before it, next child).
        stack.clear();
        // Of those that end with a Landing, where they are in `stack`, the state for a panic, the block that follows
        // without one, and whether that is still to come.
        let mut pads: Vec<(usize, Mark, u32, bool)> = vec![];
        let mut next = 0;
        loop {
            if next != NONE {
                let b = next as usize;
                let mark = self.mark();
                if !self.live[b] && self.preds.of(b).iter().any(|e| *e as usize / 2 >= b && !self.dom.dominates(b, *e as usize / 2)) {
                    // Entered from below without being a loop header; nothing is known.
                    self.live[b] = true;
                }
                if self.live[b] {
                    self.pad = None;
                    folded |= self.block(b);
                    if let Some(pad) = self.pad.take() {
                        let Term::Branch { els, .. } = &self.f.blocks[b].term else { unreachable!("it has a Landing") };
                        let els = els.to.0;
                        let own = self.dom.idom[els as usize] == b as u32 && self.preds.of(els as usize).len() == 1;
                        pads.push((stack.len(), pad, els, own));
                    }
                    stack.push((mark, self.dom.first_child[b]));
                } else {
                    // So is everything it dominates.
                    folded = true;
                }
            }
            let depth = stack.len();
            // What a panic leads to knows nothing of what the instruction would have done. It comes last.
            if let Some(&mut (at, pad, els, ref mut first)) = pads.last_mut() && at + 1 == depth {
                if std::mem::replace(first, false) { next = els; continue }
                self.leave(pad);
            }
            let Some(top) = stack.last_mut() else { return folded };
            if top.1 != NONE && let Some(&(at, .., els, _)) = pads.last() && at + 1 == depth && top.1 == els && self.preds.of(els as usize).len() == 1 {
                top.1 = self.dom.next_child[els as usize];
            }
            if top.1 != NONE {
                next = top.1;
                top.1 = self.dom.next_child[next as usize];
                continue;
            }
            let mark = top.0;
            stack.pop();
            if pads.last().is_some_and(|p| p.0 == stack.len()) { pads.pop(); }
            self.leave(mark);
            next = NONE;
        }
    }

    fn mark(&self) -> Mark {
        Mark { undo: self.undo.len(), entries: self.entries.len(), above: self.above.len(), log: self.mem.as_ref().map_or(0, |m| m.log.len()) }
    }
    fn leave(&mut self, to: Mark) {
        while self.undo.len() > to.undo {
            let Some((v, r)) = self.undo.pop() else { break };
            self.range[v.0 as usize] = r;
        }
        while self.entries.len() > to.entries {
            let Some(e) = self.entries.pop() else { break };
            self.heads[e.bucket as usize] = e.next;
        }
        while self.above.len() > to.above {
            let Some((v, .., next)) = self.above.pop() else { break };
            self.above_heads[v.0 as usize] = next;
        }
        if let Some(m) = &mut self.mem { m.log.truncate(to.log) }
    }

    /// Returns whether a branch was decided.
    fn block(&mut self, b: usize) -> bool {
        self.at = b;
        self.enter(b);
        // Reuse the previous block's input as the next output.
        let mut nodes = std::mem::take(&mut self.f.blocks[b].nodes);
        self.cur.reserve(nodes.len());
        let lands = pon_ir::cleanup() && matches!(self.f.blocks[b].term, Term::Branch { cond, .. } if matches!(self.f.node(cond).op, Op::CallC { f: pon_ir::CFn::Landing, .. }));
        for &v in &nodes {
            let Node { mut op, ty } = self.f.nodes[v.0 as usize];
            match op {
                Op::Const(c) => { self.rep[v.0 as usize] = self.constant(ty, c, Some(v)); continue }
                Op::Call { .. } | Op::CallAt { .. } | Op::Atomic { .. } | Op::CallC { .. } => {
                    let mut pool = std::mem::take(&mut self.f.pool);
                    map_operands(&mut op, &mut pool, |x| { let v = self.arg(x); self.bare(v) });
                    self.f.pool = pool;
                    if let Op::Call { callee, args, .. } = op { self.sources(callee, args) }
                }
                Op::Bin { .. } | Op::Bounds { .. } | Op::Copy { .. } if ty == Ty::Usize || ty == Ty::Unit => map_operands(&mut op, &mut [], |x| { let v = self.arg(x); self.bare(v) }),
                _ => map_operands(&mut op, &mut [], |x| self.arg(x)),
            }
            if lands && self.pad.is_none() && op.can_panic(ty) {
                if op.writes() { self.effects(op) }
                let mut term = std::mem::replace(&mut self.f.blocks[b].term, Term::Unreachable);
                if let Term::Branch { then, .. } = &mut term { self.pass(then) }
                self.f.blocks[b].term = term;
                self.pad = Some(self.mark());
            }
            self.rep[v.0 as usize] = match op {
                Op::Load { addr, off } => self.load(v, addr, off, ty),
                Op::Store { addr, off, a } => { self.store(v, addr, off, a); v }
                Op::Copy { to, from, size, align } => { self.copy(v, to, from, size, align); v }
                Op::Bounds { index, len, .. } => { self.bounds(v, op, index, len); v }
                _ => {
                    if op.writes() { self.effects(op) }
                    self.make(Some(v), op, ty)
                }
            };
        }
        nodes.clear();
        self.f.blocks[b].nodes = std::mem::replace(&mut self.cur, nodes);
        self.leave_block(b)
    }

    /// Finish the terminator and pass on what each edge says.
    fn leave_block(&mut self, b: usize) -> bool {
        let mut term = std::mem::replace(&mut self.f.blocks[b].term, Term::Unreachable);
        let mut folded = false;
        if let Term::Branch { cond, .. } = &mut term {
            *cond = self.arg(*cond);
            if let Op::Const(c) = self.op(*cond) {
                let Term::Branch { then, els, .. } = term else { unreachable!() };
                term = Term::Jump(if c != 0 { then } else { els });
                folded = true;
            }
        }
        match &mut term {
            Term::Return(Some(v)) => *v = self.arg(*v),
            Term::Jump(e) => self.pass(e),
            Term::Branch { cond, then, els } => {
                let c = *cond;
                for (e, truth) in [(then, true), (els, false)] {
                    if truth && self.pad.is_some() { continue }
                    if e.args.is_empty() { self.live[e.to.0 as usize] = true; continue }
                    let mark = self.mark();
                    self.assume(c, truth, 0);
                    self.pass(e);
                    self.leave(mark);
                }
            }
            _ => {}
        }
        self.f.blocks[b].term = term;
        folded
    }

    fn pass(&mut self, e: &mut Edge) {
        let to = e.to.0 as usize;
        self.live[to] = true;
        for (i, a) in e.args.iter_mut().enumerate() {
            *a = self.arg(*a);
            let r = self.range[a.0 as usize];
            let inc = &mut self.incoming[self.base[to] as usize + i];
            inc.range = Some(inc.range.map_or(r, |x| x.join(r)));
            inc.mixed |= *inc.same.get_or_insert(*a) != *a;
        }
    }

    /// Learn what holds at the start of a block.
    fn enter(&mut self, b: usize) {
        if b == 0 { return }
        if let Some(m) = &mut self.mem { m.log.extend(m.between[b].list.iter().map(|&w| (w, Source::Unknown))) }
        let params = std::mem::take(&mut self.f.blocks[b].params);
        let below = self.preds.of(b).iter().filter(|&&e| e as usize / 2 >= b).count();
        if below == 0 {
            for (i, &p) in params.iter().enumerate() {
                let inc = self.incoming[self.base[b] as usize + i];
                match inc.same {
                    Some(v) if !inc.mixed => self.rep[p.0 as usize] = v,
                    _ => if let Some(r) = inc.range { self.define(p, r) }
                }
            }
            if let [e] = *self.preds.of(b) { self.assume_edge(e) }
        } else if self.preds.of(b).iter().all(|&e| (e as usize / 2) < b || self.dom.dominates(b, e as usize / 2)) {
            self.header(b, &params);
        }
        self.f.blocks[b].params = params;
    }

    fn assume_edge(&mut self, e: u32) {
        if let Term::Branch { cond, .. } = self.f.blocks[e as usize / 2].term { self.assume(cond, e % 2 == 0, 0) }
    }

    // -------------------------------------------- Loops

    fn header(&mut self, b: usize, params: &[Value]) {
        // Incoming edges are sorted by source.
        let below = self.preds.of(b).partition_point(|&e| (e as usize / 2) < b);
        // What the only way into the loop says is about values from before it, so it stays true.
        if below == 1 { self.assume_edge(self.preds.of(b)[0]) }
        let mut steps = vec![];
        let raw = |w: &Self, e: u32, i: usize| resolve(&w.rep, edge(w.f, e).args[i]);
        // Parameters that only go up or down from their first value.
        let mut one_way: Vec<(CmpOp, Value, Value)> = vec![];
        for (i, &p) in params.iter().enumerate() {
            let inc = self.incoming[self.base[b] as usize + i];
            let Some(first) = inc.range else { continue };
            let below = &self.preds.of(b)[below..];
            if let (Some(v), false) = (inc.same, inc.mixed) && below.iter().all(|&e| { let a = raw(self, e, i); a == p || a == v }) {
                self.rep[p.0 as usize] = v;
                continue;
            }
            // Zipped iterators and enumerate often count in step. With one
            // back edge, equal starts and increments suffice even across wrap.
            if let [e] = below[..] && !inc.mixed && self.f.ty(p).is_int() && i < 16 {
                let stride = |j: usize| match self.op(raw(self, e, j)) {
                    Op::Bin { op: BinOp::Add, a, b, .. } if a == params[j] => match self.op(b) {
                        Op::Const(n) => Some(n),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(n) = stride(i) && let Some(j) = (0..i).find(|&j| {
                    let prev = self.incoming[self.base[b] as usize + j];
                    !prev.mixed && prev.same == inc.same && stride(j) == Some(n)
                }) {
                    self.rep[p.0 as usize] = resolve(&self.rep, params[j]);
                    continue;
                }
            }
            if !self.use_ranges || self.f.ty(p).is_float() { continue }
            // Find bounds that hold at first and that each turn of the loop keeps.
            let all = Range::of(self.f.ty(p));
            let mut r = first;
            steps.clear();
            for &e in below {
                let x = raw(self, e, i);
                let mut budget = 24;
                let step = self.step(x, p, b, &mut budget);
                let (gx, gp) = (self.guard(x, e, b), self.guard(p, e, b));
                if let Some(net) = step.net {
                    let lo = gx.lo.max(gp.lo + net.lo).max(all.lo);
                    let hi = gx.hi.min(gp.hi + net.hi).min(all.hi);
                    if net.lo < 0 { r.lo = r.lo.min(lo) }
                    if net.hi > 0 { r.hi = r.hi.max(hi) }
                }
                if let Some(other) = step.other { r = r.join(other.meet(gx)) }
                steps.push((step, gp));
            }
            // The steps were taken as exact, so none of them may wrap.
            let exact = steps.iter().all(|(s, gp)| s.wrap.is_none_or(|w| {
                let p = gp.meet(r);
                p.lo + w.lo >= all.lo && p.hi + w.hi <= all.hi
            }));
            if !exact { continue }
            self.define(p, r);
            let Some(v) = inc.same.filter(|&v| !inc.mixed && !matches!(self.op(v), Op::Const(_))) else { continue };
            let every = |ok: fn(Range) -> bool| steps.iter().all(|(s, _)| s.other.is_none() && s.net.is_some_and(ok));
            if every(|net| net.hi <= 0) { one_way.push((CmpOp::Le, p, v)) } else if every(|net| net.lo >= 0) { one_way.push((CmpOp::Ge, p, v)) }
        }
        for (op, p, v) in one_way { self.fact(op, p, v, 0) }
        // `while a < b` tested both before the loop and at its end holds inside.
        if below != 1 || self.preds.of(b).len() != 2 || !self.use_ranges { return }
        let (enter, again) = (self.preds.of(b)[0], self.preds.of(b)[1]);
        if enter / 2 != self.dom.idom[b] { return }
        // Folding a branch to its second successor keeps the old edge ID until the walk ends.
        let first = match &self.f.blocks[enter as usize / 2].term { Term::Jump(e) => &e.args, _ => &edge(self.f, enter).args };
        let Term::Branch { cond, .. } = self.f.blocks[again as usize / 2].term else { return };
        let mut truth = again % 2 == 0;
        let mut cond = resolve(&self.rep, cond);
        while let Op::Not(a) = self.op(cond) { cond = resolve(&self.rep, a); truth = !truth }
        let Op::Cmp { op, mut a, b: mut c } = self.op(cond) else { return };
        if self.ty(a).is_float() { return }
        let mut op = if truth { op } else { invert(op) };
        if matches!(op, CmpOp::Gt | CmpOp::Ge) { op = swap(op); std::mem::swap(&mut a, &mut c) }
        let map = |w: &Self, v: Value| -> Option<(Value, Value)> {
            let v = resolve(&w.rep, v);
            for (i, &p) in params.iter().enumerate() {
                if raw(w, again, i) == v { return Some((resolve(&w.rep, p), first[i])) }
            }
            // Otherwise it must come from outside the loop.
            match w.home[v.0 as usize] {
                (h, _) if h != NONE => ((h as usize) < b).then_some((v, v)),
                (_, visited) => (visited == 1).then_some((v, v)),
            }
        };
        // `x + 1 < c` at the end says something about the next x, or if that
        // is not what it goes on with, about x.
        let mut left = map(self, a);
        if left.is_none() && let Some(x) = self.less_by(op, a) { op = CmpOp::Lt; left = map(self, x) }
        let (Some((x, x0)), Some((y, y0))) = (left, map(self, c)) else { return };
        if x == y || matches!(self.op(x), Op::Const(_)) || matches!(self.op(y), Op::Const(_)) { return }
        let mark = self.mark();
        self.assume_edge(enter);
        let (x0, y0) = (self.arg(x0), self.arg(y0));
        let holds = self.known(op, x0, y0) == Some(true);
        self.leave(mark);
        if !holds { return }
        self.fact(op, x, y, 0);
    }

    /// For `x + c < y` or `x + c <= y` with c > 0, where the sum does not
    /// wrap: x, which is then less than y too.
    fn less_by(&self, op: CmpOp, a: Value) -> Option<Value> {
        let Op::Bin { op: BinOp::Add, a: x, b: c, trap, .. } = self.op(resolve(&self.rep, a)) else { return None };
        let (x, c) = (resolve(&self.rep, x), resolve(&self.rep, c));
        let (rx, rc) = (self.range[x.0 as usize], self.range[c.0 as usize]);
        let exact = trap || rx.hi + rc.hi <= Range::of(self.ty(a)).hi;
        (matches!(op, CmpOp::Lt | CmpOp::Le) && rc.lo > 0 && exact).then_some(x)
    }

    /// Record that a comparison of two values that are not constants holds.
    fn fact(&mut self, op: CmpOp, x: Value, y: Value, depth: u32) {
        let fact = match op {
            CmpOp::Gt => Op::Cmp { op: CmpOp::Lt, a: y, b: x },
            CmpOp::Ge => Op::Cmp { op: CmpOp::Le, a: y, b: x },
            CmpOp::Eq | CmpOp::Ne if x > y => Op::Cmp { op, a: y, b: x },
            _ => Op::Cmp { op, a: x, b: y },
        };
        // The node carries the fact and is never used as a value.
        let v = match self.find(&fact, Ty::Bool) { Some(v) => v, None => { let v = self.push(fact, Ty::Bool); self.remember(v); v } };
        self.assume(v, true, depth);
    }

    /// Express `x` as `p` plus something, where `p` is a parameter of block `b`.
    fn step(&self, x: Value, p: Value, b: usize, budget: &mut u32) -> Step {
        let x = resolve(&self.rep, x);
        if x == p { return Step { net: Some(Range::one(0)), other: None, wrap: None } }
        let unknown = Step { net: None, other: Some(self.range[x.0 as usize]), wrap: None };
        if *budget == 0 { return unknown }
        *budget -= 1;
        let join = |a: Option<Range>, b: Option<Range>| match (a, b) { (Some(a), Some(b)) => Some(a.join(b)), (a, b) => a.or(b) };
        let either = |s: Step, t: Step| Step { net: join(s.net, t.net), other: join(s.other, t.other), wrap: join(s.wrap, t.wrap) };
        let shifted = |s: Step, by: Range, trap: bool| {
            let (Some(net), None) = (s.net, s.other) else { return unknown };
            let net = Some(Range { lo: net.lo + by.lo, hi: net.hi + by.hi });
            Step { net, other: None, wrap: if trap { s.wrap } else { join(s.wrap, net) } }
        };
        let range = |v: Value| self.range[resolve(&self.rep, v).0 as usize];
        match self.op(x) {
            Op::Bin { op: BinOp::Add, a, b: c, trap, .. } => {
                let s = shifted(self.step(a, p, b, budget), range(c), trap);
                if s.net.is_some() { s } else { shifted(self.step(c, p, b, budget), range(a), trap) }
            }
            Op::Bin { op: BinOp::Sub, a, b: c, trap, .. } => {
                let by = range(c);
                shifted(self.step(a, p, b, budget), Range { lo: -by.hi, hi: -by.lo }, trap)
            }
            // These never make a value that is not negative larger.
            Op::Bin { op: BinOp::Shr | BinOp::Div | BinOp::Rem | BinOp::And, a, .. } | Op::DivUnchecked { a, .. } | Op::RemUnchecked { a, .. }
                if !self.f.ty(x).is_signed() => {
                let s = self.step(a, p, b, budget);
                let (Some(net), None) = (s.net, s.other) else { return unknown };
                // A bound on the result itself may be better.
                if range(x).hi < Range::of(self.f.ty(x)).hi && net.hi > 0 { return unknown }
                Step { net: Some(Range { lo: -Range::of(self.f.ty(x)).hi, hi: net.hi }), ..s }
            }
            Op::Select { a, b: c, .. } => either(self.step(a, p, b, budget), self.step(c, p, b, budget)),
            Op::Param => {
                let (h, i) = self.home[x.0 as usize];
                if h == NONE || h as usize <= b { return unknown }
                let mut all: Option<Step> = None;
                for &e in self.preds.of(h as usize) {
                    if e / 2 >= h { return unknown }
                    let s = self.step(edge(self.f, e).args[i as usize], p, b, budget);
                    all = Some(all.map_or(s, |a| either(a, s)));
                }
                all.unwrap_or(unknown)
            }
            _ => unknown,
        }
    }

    /// What the branches that lead from block `b` back to it along edge `e` say about `v`.
    fn guard(&self, v: Value, mut e: u32, b: usize) -> Range {
        let mut r = Range::of(self.f.ty(v));
        for _ in 0..12 {
            let from = e as usize / 2;
            if let Term::Branch { cond, .. } = self.f.blocks[from].term { self.guarded(v, cond, e % 2 == 0, &mut r, 0) }
            if from == b { break }
            let [up] = *self.preds.of(from) else {
                let d = self.dom.idom[from] as usize;
                if d < b || d == from { break }
                // Go on above the join, knowing nothing about how `d` was left.
                if d == b { break }
                let [up] = *self.preds.of(d) else { break };
                e = up;
                continue;
            };
            e = up;
        }
        r
    }
    fn guarded(&self, v: Value, cond: Value, truth: bool, r: &mut Range, depth: u32) {
        if depth > 4 { return }
        match self.op(resolve(&self.rep, cond)) {
            Op::Not(a) => self.guarded(v, a, !truth, r, depth + 1),
            Op::Bin { op, a, b, .. } if op == if truth { BinOp::And } else { BinOp::Or } => {
                self.guarded(v, a, truth, r, depth + 1);
                self.guarded(v, b, truth, r, depth + 1);
            }
            Op::Cmp { op, a, b } => {
                let (a, b) = (resolve(&self.rep, a), resolve(&self.rep, b));
                let op = if truth { op } else { invert(op) };
                let (op, other) = if a == v { (op, b) } else if b == v { (swap(op), a) } else { return };
                let o = self.range[other.0 as usize];
                match op {
                    CmpOp::Lt => r.hi = r.hi.min(o.hi - 1),
                    CmpOp::Le => r.hi = r.hi.min(o.hi),
                    CmpOp::Gt => r.lo = r.lo.max(o.lo + 1),
                    CmpOp::Ge => r.lo = r.lo.max(o.lo),
                    CmpOp::Eq => *r = r.meet(o),
                    CmpOp::Ne if o.is_one() => {
                        if r.lo == o.lo { r.lo += 1 }
                        if r.hi == o.lo { r.hi -= 1 }
                    }
                    CmpOp::Ne => {}
                }
            }
            _ => {}
        }
    }

    // -------------------------------------------- Facts

    /// Set the range a value has wherever it exists, so this is never undone.
    fn define(&mut self, v: Value, r: Range) {
        let r = r.meet(Range::of(self.ty(v)));
        if r.lo <= r.hi && (self.use_ranges || r.is_one()) { self.range[v.0 as usize] = r }
    }
    fn set_range(&mut self, v: Value, r: Range) {
        let old = self.range[v.0 as usize];
        let new = r.meet(old);
        // An empty range means that this code never runs; keep what is known.
        if new == old || new.lo > new.hi || !self.use_ranges && !new.is_one() { return }
        self.undo.push((v, old));
        self.range[v.0 as usize] = new;
    }
    /// Set a range, and what it says about the values `v` was computed from.
    fn narrow(&mut self, v: Value, r: Range) {
        let mut v = v;
        let mut r = r;
        for _ in 0..4 {
            self.set_range(v, r);
            match self.op(v) {
                Op::Cast(a) if self.range[a.0 as usize].within(Range::of(self.f.ty(v))) => v = a,
                Op::Bin { op: op @ (BinOp::Add | BinOp::Sub), a, b, .. } => {
                    let (ra, rb) = (self.range[a.0 as usize], self.range[b.0 as usize]);
                    if !rb.is_one() || exact(op, ra, rb).is_none_or(|x| !x.within(Range::of(self.f.ty(v)))) { return }
                    let c = if op == BinOp::Add { -rb.lo } else { rb.lo };
                    r = Range { lo: r.lo + c, hi: r.hi + c };
                    v = a;
                }
                _ => return,
            }
        }
    }

    /// Condition `c` is known to be `truth` from here on.
    fn assume(&mut self, c: Value, truth: bool, depth: u32) {
        if depth > 6 || matches!(self.op(c), Op::Const(_)) { return }
        self.set_range(c, Range::one(truth as i128));
        match self.op(c) {
            Op::Not(a) => self.assume(a, !truth, depth + 1),
            Op::Bin { op, a, b, .. } if op == if truth { BinOp::And } else { BinOp::Or } => {
                self.assume(a, truth, depth + 1);
                self.assume(b, truth, depth + 1);
            }
            Op::Cmp { op, a, b } if !self.ty(a).is_float() => {
                self.compared[a.0 as usize] = true;
                self.compared[b.0 as usize] = true;
                self.relate(if truth { op } else { invert(op) }, a, b, depth);
            }
            _ => {}
        }
    }
    /// `a op b` is known to hold from here on.
    fn relate(&mut self, op: CmpOp, a: Value, b: Value, depth: u32) {
        let (ra, rb) = (self.range[a.0 as usize], self.range[b.0 as usize]);
        let (na, nb) = match op {
            CmpOp::Lt => (Range { hi: rb.hi - 1, ..ra }, Range { lo: ra.lo + 1, ..rb }),
            CmpOp::Le => (Range { hi: rb.hi, ..ra }, Range { lo: ra.lo, ..rb }),
            CmpOp::Gt => (Range { lo: rb.lo + 1, ..ra }, Range { hi: ra.hi - 1, ..rb }),
            CmpOp::Ge => (Range { lo: rb.lo, ..ra }, Range { hi: ra.hi, ..rb }),
            CmpOp::Eq => (rb, ra),
            CmpOp::Ne => {
                let cut = |r: Range, o: Range| if !o.is_one() { r } else {
                    Range { lo: r.lo + (r.lo == o.lo) as i128, hi: r.hi - (r.hi == o.lo) as i128 }
                };
                (cut(ra, rb), cut(rb, ra))
            }
        };
        self.narrow(a, na);
        self.narrow(b, nb);
        // `a + 1 != 0` was turned into this, and it is `a + 1` that is of interest: a new length.
        if op == CmpOp::Ne && self.ty(a) == Ty::Usize && rb == Range::one(Range::of(Ty::Usize).hi)
 {
            let one = self.int(Ty::Usize, 1);
            if let Some(next) = self.find(&plain(BinOp::Add, a, one), Ty::Usize) { self.narrow(next, Range { lo: 1, ..self.range[next.0 as usize] }) }
        }
        let (op, a, b) = if matches!(op, CmpOp::Gt | CmpOp::Ge) { (swap(op), b, a) } else { (op, a, b) };
        if !self.use_ranges { return }
        if self.bounds && matches!(op, CmpOp::Lt | CmpOp::Le) {
            self.above.push((a, b, op == CmpOp::Lt, self.above_heads[a.0 as usize]));
            self.above_heads[a.0 as usize] = self.above.len() as u32 - 1;
        }
        if !matches!(self.op(b), Op::Const(_)) && let Some(x) = self.less_by(op, a) && x != b && !matches!(self.op(x), Op::Const(_)) {
            self.fact(CmpOp::Lt, x, b, depth + 1);
        }
    }

    /// The outcome of a comparison, from ranges and from comparisons already decided.
    fn known(&self, op: CmpOp, a: Value, b: Value) -> Option<bool> {
        if a == b { return Some(orders(op) & 2 != 0) }
        if let Some(r) = decide(op, self.range[a.0 as usize], self.range[b.0 as usize]) { return Some(r) }
        if !self.compared[a.0 as usize] || !self.compared[b.0 as usize] || !self.use_ranges { return None }
        settle(op, self.order_of(a, b))
    }
    /// Possible orders of two values, as in `orders`.
    fn order_of(&self, a: Value, b: Value) -> u8 {
        let mut possible = 7;
        let mut look = |op: CmpOp, x: Value, y: Value, flip: bool| {
            let Some(v) = self.find(&Op::Cmp { op, a: x, b: y }, Ty::Bool) else { return };
            let r = self.range[v.0 as usize];
            if !r.is_one() { return }
            let op = if flip { swap(op) } else { op };
            possible &= if r.lo != 0 { orders(op) } else { !orders(op) };
        };
        look(CmpOp::Lt, a, b, false);
        look(CmpOp::Le, a, b, false);
        look(CmpOp::Lt, b, a, true);
        look(CmpOp::Le, b, a, true);
        // As `compare` puts them: a constant is on the right.
        let last = |v: Value| (matches!(self.op(v), Op::Const(_)), v);
        let (x, y) = if last(a) > last(b) { (b, a) } else { (a, b) };
        look(CmpOp::Eq, x, y, false);
        look(CmpOp::Ne, x, y, false);
        possible & 7
    }

    // -------------------------------------------- Nodes

    fn op(&self, v: Value) -> Op { self.f.nodes[v.0 as usize].op }
    fn ty(&self, v: Value) -> Ty { self.f.nodes[v.0 as usize].ty }

    /// The best name for `v` here.
    fn arg(&mut self, v: Value) -> Value {
        let v = resolve(&self.rep, v);
        let r = self.range[v.0 as usize];
        if r.is_one() && !matches!(self.op(v), Op::Const(_)) {
            let ty = self.ty(v);
            return self.constant(ty, mask(ty, r.lo as u64), None);
        }
        v
    }

    /// Without the mark that it is an address.
    fn bare(&self, v: Value) -> Value { marked(self.f, self.op(v), self.ty(v)).unwrap_or(v) }

    fn push(&mut self, op: Op, ty: Ty) -> Value {
        let v = Value(self.f.nodes.len() as u32);
        let node = Node { op, ty };
        self.f.nodes.push(node);
        self.rep.push(v);
        self.range.push(Range::initial(&node));
        self.compared.push(false);
        self.home.push((NONE, 0));
        if self.bounds { self.above_heads.push(NONE) }
        if let Some(m) = &mut self.mem { m.slots.of.push(NONE); m.slots.note(v, &op); }
        v
    }

    fn constant(&mut self, ty: Ty, bits: u64, own: Option<Value>) -> Value {
        let h = ((bits ^ (ty as u64) << 60).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32) as usize & (self.const_heads.len() - 1);
        let mut i = self.const_heads[h];
        while i != NONE {
            let v = self.consts[i as usize];
            if self.f.nodes[v.0 as usize] == (Node { op: Op::Const(bits), ty }) { return v }
            i = self.const_next[i as usize];
        }
        let v = match own { Some(v) => v, None => self.push(Op::Const(bits), ty) };
        self.const_next.push(self.const_heads[h]);
        self.const_heads[h] = self.consts.len() as u32;
        self.consts.push(v);
        v
    }
    fn int(&mut self, ty: Ty, v: i128) -> Value { self.constant(ty, mask(ty, v as u64), None) }
    /// The mathematical value of a constant.
    fn value(&self, v: Value) -> Option<i128> {
        match self.op(v) { Op::Const(c) => Some(wide(self.ty(v), c)), _ => None }
    }

    fn bucket(&self, op: &Op) -> usize {
        // Mix the opcode into the low bits too. The bucket uses bits
        // starting at 32 of the product, so high opcode bits disappear.
        let key = |k: u64, a: u32, b: u32| (a as u64) << 28 ^ (b as u64) << 6 ^ k;
        let k = match *op {
            Op::Bin { op, a, b, .. } => key(op as u64, a.0, b.0),
            Op::DivUnchecked { a, b } => key(BinOp::Div as u64, a.0, b.0),
            Op::RemUnchecked { a, b } => key(BinOp::Rem as u64, a.0, b.0),
            Op::Cmp { op, a, b } => key(16 + op as u64, a.0, b.0),
            Op::Not(a) => key(30, a.0, 0),
            Op::Neg { a, .. } => key(31, a.0, 0),
            Op::Cast(a) => key(32, a.0, 0),
            Op::Bits(a) => key(46, a.0, 0),
            Op::Select { cond, a, b } => key(33, a.0, b.0) ^ (cond.0 as u64) << 14,
            Op::MulHi { a, b } => key(34, a.0, b.0),
            Op::Float { op, a } => key(35, a.0, op as u32),
            Op::Fma { a, b, c } => key(45, a.0, b.0) ^ (c.0 as u64) << 14,
            Op::Bit { op, a } => key(42, a.0, op as u32),
            Op::Rotate { left, a, b } => key(43 + left as u64, a.0, b.0),
            Op::SlotAddr(s) => key(36, s.0, 0),
            Op::StrAddr(s) => key(37, s, 0),
            Op::TableAddr(n) => key(40, n, 0),
            Op::FnAddr(s) => key(41, s.0, 0),
            Op::Load { addr, off } => key(38, addr.0, off as u32),
            Op::CallC { f, args } => key(39, f as u32, self.f.args(args).first().map_or(0, |a| a.0)),
            _ => 0,
        };
        (k.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32) as usize & (self.heads.len() - 1)
    }
    /// An available value that equals `op` and has made every check `op` would make.
    fn find(&self, op: &Op, ty: Ty) -> Option<Value> { self.entry(op, ty).map(|e| e.v) }
    fn entry(&self, op: &Op, ty: Ty) -> Option<&Entry> {
        self.in_bucket(self.bucket(op), op, ty)
    }
    fn in_bucket(&self, bucket: usize, op: &Op, ty: Ty) -> Option<&Entry> {
        let mut i = self.heads[bucket];
        while i != NONE {
            let e = &self.entries[i as usize];
            let n = &self.f.nodes[e.v.0 as usize];
            // A division counts as checked either way: without a check, the
            // same operands were proved safe on the way here.
            let equal = n.ty == ty && match (*op, n.op) {
                (Op::Bin { op, a, b, trap, .. }, Op::Bin { op: op2, a: a2, b: b2, trap: trap2, .. }) =>
                    (op, a, b) == (op2, a2, b2) && (trap2 || !trap),
                (Op::Bin { op: BinOp::Div, a, b, .. } | Op::DivUnchecked { a, b }, Op::DivUnchecked { a: a2, b: b2 } | Op::Bin { op: BinOp::Div, a: a2, b: b2, .. })
                | (Op::Bin { op: BinOp::Rem, a, b, .. } | Op::RemUnchecked { a, b }, Op::RemUnchecked { a: a2, b: b2 } | Op::Bin { op: BinOp::Rem, a: a2, b: b2, .. }) =>
                    (a, b) == (a2, b2),
                (Op::Neg { a, trap, .. }, Op::Neg { a: a2, trap: trap2, .. }) => a == a2 && (trap2 || !trap),
                (Op::Bin { .. }, _) | (Op::Neg { .. }, _) => false,
                (Op::CallC { f, args }, Op::CallC { f: f2, args: args2 }) => f == f2 && self.f.args(args) == self.f.args(args2),
                (x, y) => x == y,
            };
            if equal { return Some(e) }
            i = e.next;
        }
        None
    }
    fn remember(&mut self, v: Value) {
        self.insert(v, self.bucket(&self.op(v)));
    }
    fn insert(&mut self, v: Value, bucket: usize) {
        let bucket = bucket as u32;
        let log = self.mem.as_ref().map_or(0, |m| m.log.len() as u32);
        self.entries.push(Entry { v, bucket, next: self.heads[bucket as usize], log });
        self.heads[bucket as usize] = self.entries.len() as u32 - 1;
    }

    /// Simplify a node whose operands are final. Returns the value to use for
    /// it, which is `own` if the node has to stay.
    fn make(&mut self, own: Option<Value>, op: Op, ty: Ty) -> Value {
        let op = match op {
            Op::Bin { op, a, b, trap, loc } => match self.bin(own, op, a, b, trap, loc, ty) { Ok(v) => return v, Err(op) => op },
            Op::DivUnchecked { a, b } => match self.divide(own, BinOp::Div, a, b, None, ty) { Ok(v) => return v, Err(op) => op },
            Op::RemUnchecked { a, b } => match self.divide(own, BinOp::Rem, a, b, None, ty) { Ok(v) => return v, Err(op) => op },
            Op::Cmp { op, a, b } => match self.compare(own, op, a, b) { Ok(v) => return v, Err(op) => op },
            Op::Not(a) => match self.op(a) {
                Op::Const(c) => return self.constant(ty, mask(ty, !c), None),
                Op::Not(x) => return x,
                // Only == and != are opposites when there is a NaN.
                Op::Cmp { op, a, b } if !self.ty(a).is_float() || matches!(op, CmpOp::Eq | CmpOp::Ne) => return self.make(own, Op::Cmp { op: invert(op), a, b }, ty),
                _ => op,
            },
            Op::Neg { a, loc, .. } if ty.is_float() => match self.op(a) {
                Op::Const(c) => return self.constant(ty, c ^ 1 << (ty.bits() - 1), None),
                Op::Neg { a, .. } => return a,
                // Not a subtraction, which would give 0 for x - x either way.
                _ => Op::Neg { a, trap: false, loc },
            },
            Op::Neg { a, trap, loc } => {
                let all = Range::of(ty);
                let trap = trap && self.range[a.0 as usize].lo == all.lo;
                match self.op(a) {
                    Op::Const(c) if !trap => return self.constant(ty, mask(ty, c.wrapping_neg()), None),
                    Op::Neg { a, trap: false, .. } if !trap => return a,
                    Op::Bin { op: BinOp::Sub, a, b, trap: false, .. } if !trap => return self.make(own, plain(BinOp::Sub, b, a), ty),
                    _ => Op::Neg { a, trap, loc },
                }
            }
            Op::Cast(a) => match self.cast(own, a, ty) { Ok(v) => return v, Err(op) => op },
            Op::Bits(a) => match self.op(a) {
                Op::Const(c) => return self.constant(ty, c, None),
                Op::Bits(x) => return self.recast(own, x, ty),
                // Whether the number has a sign makes no difference.
                Op::Cast(x) if ty.is_float() && self.ty(x).is_int() && self.ty(x).size() == ty.size() => Op::Bits(x),
                _ => Op::Bits(a),
            },
            Op::Select { cond, a, b } => match self.select(own, cond, a, b, ty) { Ok(v) => return v, Err(op) => op },
            Op::Float { op, a } => {
                let whole = |w: &Self, v: Value| match w.op(v) {
                    Op::Float { op: FloatOp::Floor | FloatOp::Ceil | FloatOp::Trunc | FloatOp::Round, .. } => true,
                    Op::Cast(x) => w.ty(x).is_int(),
                    _ => false,
                };
                match (op, self.op(a)) {
                    (_, Op::Const(c)) => return self.constant(ty, interp::float(op, ty, c), None),
                    (FloatOp::Abs, Op::Float { op: FloatOp::Abs, .. }) => return a,
                    (FloatOp::Abs, Op::Neg { a, .. }) => return self.make(own, Op::Float { op, a }, ty),
                    (FloatOp::Floor | FloatOp::Ceil | FloatOp::Trunc | FloatOp::Round, _) if whole(self, a) => return a,
                    _ => Op::Float { op, a },
                }
            }
            Op::Fma { a, b, c } => match (self.op(a), self.op(b), self.op(c)) {
                (Op::Const(x), Op::Const(y), Op::Const(z)) => return self.constant(ty, interp::fma(ty, x, y, z), None),
                _ => Op::Fma { a, b, c },
            },
            Op::Bit { op, a } => match (op, self.op(a)) {
                (_, Op::Const(c)) => return self.constant(ty, interp::bit(op, self.ty(a), c), None),
                (BitOp::SwapBytes, _) if ty.bits() == 8 => return a,
                (BitOp::SwapBytes, Op::Bit { op: BitOp::SwapBytes, a: x }) => return x,
                (BitOp::ReverseBits, Op::Bit { op: BitOp::ReverseBits, a: x }) => return x,
                _ => Op::Bit { op, a },
            },
            Op::Rotate { left, a, b } => match (self.op(a), self.op(b)) {
                (Op::Const(x), Op::Const(y)) => return self.constant(ty, interp::rotate(left, ty, x, y), None),
                (Op::Const(0), _) => return a,
                (_, Op::Const(c)) if (c as u32) & (ty.bits() - 1) == 0 => return a,
                _ => Op::Rotate { left, a, b },
            },
            Op::MulHi { a, b } => {
                let (a, b) = if a > b { (b, a) } else { (a, b) };
                match (self.op(a), self.op(b)) {
                    (Op::Const(x), Op::Const(y)) => return self.constant(ty, interp::mul_hi(ty, x, y), None),
                    (Op::Const(0), _) | (_, Op::Const(0)) => return self.constant(ty, 0, None),
                    _ => Op::MulHi { a, b },
                }
            }
            // Which function it is has turned out.
            Op::CallAt { args } if let Some(Op::FnAddr(callee)) = self.f.args(args).last().map(|&a| self.op(a)) => Op::Call { caller: pon_ssa::Loc { func: self.f.sym, pos: pon_ir::Pos::LIBRARY }, callee, args: Args { len: args.len - 1, ..args } },
            Op::CallC { f, args } if f.is_pure() => {
                let consts: Option<Vec<u64>> = self.f.args(args).iter().map(|&a| if let Op::Const(c) = self.op(a) { Some(c) } else { None }).collect();
                if let Some(r) = consts.and_then(|c| interp::pure(f, &c)) { return self.constant(ty, r, None) }
                op
            }
            op => op,
        };
        let reusable = match op {
            Op::Bin { .. } | Op::Cmp { .. } | Op::Not(_) | Op::Neg { .. } | Op::Cast(_) | Op::Bits(_) | Op::Select { .. } | Op::MulHi { .. } | Op::DivUnchecked { .. }
            | Op::RemUnchecked { .. } | Op::Float { .. } | Op::Fma { .. } | Op::Bit { .. } | Op::Rotate { .. } | Op::SlotAddr(_) | Op::StrAddr(_) | Op::TableAddr(_) | Op::FnAddr(_) => true,
            Op::CallC { f, .. } => f.is_pure(),
            _ => false,
        };
        let bucket = reusable.then(|| self.bucket(&op));
        if let Some(i) = bucket && let Some(e) = self.in_bucket(i, &op, ty) { return e.v }
        let v = match own { Some(v) => { self.keep(v, op); v } None => { let v = self.push(op, ty); self.keep(v, op); v } };
        if let Some(i) = bucket { self.insert(v, i) }
        self.learn(v, op, ty);
        v
    }
    /// The node stays, or is added, with operands that are final.
    fn keep(&mut self, v: Value, op: Op) {
        self.f.nodes[v.0 as usize].op = op;
        self.home[v.0 as usize].1 = 1;
        if let Some(m) = &mut self.mem { m.slots.note(v, &op); }
        self.cur.push(v);
    }

    // -------------------------------------------- Memory

    fn place(&self, m: &Memory, addr: Value, off: i64, size: u64) -> Place {
        mem::place(self.f, &m.slots, addr, off, size, |v| self.range[v.0 as usize].small())
    }
    /// The same address with constants moved into the offset, where instructions
    /// have room for them.
    fn flat(&self, mut addr: Value, mut off: i32, size: u32) -> (Value, i32) {
        for _ in 0..8 {
            let (x, c, sign) = match self.op(addr) {
                Op::Bin { op: BinOp::Add, a, b, .. } => (a, b, 1),
                Op::Bin { op: BinOp::Sub, a, b, .. } => (a, b, -1),
                op => match marked(self.f, op, self.ty(addr)) { Some(x) => { addr = x; continue } None => break },
            };
            let Op::Const(c) = self.op(c) else { break };
            // An address below the object may be written as adding nearly 2^64.
            let new = off as i128 + sign * (c as i64 as i128);
            if new < -256 || new > 4095 * size as i128 { break }
            (addr, off) = (x, new as i32);
        }
        (addr, off)
    }

    /// Note what a node that is not a store or copy writes.
    fn effects(&mut self, op: Op) {
        let Some(m) = &mut self.mem else { return };
        let Memory { slots, log, .. } = m;
        mem::touches(self.f, slots, self.lent, &op, Ty::Unit, |v| self.range[v.0 as usize].small(), |w, _, writes| if writes { log.push((w, Source::Unknown)) });
    }

    /// What a load would give if it is known, or else the best place to load from.
    /// `exact`: the bytes in memory are asked for, not what a valid load would find.
    fn known_at(&mut self, addr: Value, off: i32, ty: Ty, exact: bool) -> Result<Value, (Value, i32)> {
        let size = ty.size();
        let (mut addr, mut off) = self.flat(addr, off, size);
        for _ in 0..4 {
            let Some(m) = &self.mem else { break };
            let p = self.place(m, addr, off as i64, size as u64);
            let p = if exact { p } else { p.of_type(ty) };
            let untouched = |from: usize, p: &Place| m.log.len() - from <= MAX_LOG && !m.log[from..].iter().any(|w| w.0.hits(p, &m.slots));
            if let Some(e) = self.entry(&Op::Load { addr, off }, ty) && untouched(e.log as usize, &p) { let v = e.v; return Ok(self.arg(v)) }
            let Some(i) = m.log.iter().enumerate().rev().take(MAX_LOG).find(|(_, w)| w.0.hits(&p, &m.slots)).map(|w| w.0) else { break };
            let (Write::At(w), source) = m.log[i] else { break };
            match source {
                Source::Value(v) if mem::same(&w, &p) && self.ty(v) == ty => return Ok(self.arg(v)),
                // A bool in an enum may also be the byte that says which variant it is.
                Source::Value(v) if !exact && mem::same(&w, &p) => match self.other_type(v, ty) { Some(v) => return Ok(v), None => break },
                Source::Copy { from, .. } if w.base == p.base && w.index == p.index && w.index != Index::Other => {
                    let at = p.off.wrapping_sub(w.off);
                    if at < 0 || at + p.size as i64 > w.size as i64 { break }
                    // The two sides of a copy are apart, or it changed nothing.
                    if !untouched(i + 1, &self.place(m, from, at, size as u64)) { break }
                    (addr, off) = self.flat(from, at as i32, size);
                }
                _ => break,
            }
        }
        Err((addr, off))
    }

    /// The bool `v` as a byte, or the other way round if it certainly is one; a decimal as the number with its bits, or back.
    fn other_type(&mut self, v: Value, ty: Ty) -> Option<Value> {
        match (self.ty(v), ty, self.op(v)) {
            (Ty::Bool, Ty::U8, Op::Const(c)) => Some(self.int(ty, c as i128)),
            (Ty::Bool, Ty::U8, _) => Some(self.make(None, Op::Cast(v), ty)),
            (Ty::U8, Ty::Bool, Op::Const(c)) if c < 2 => Some(self.int(ty, c as i128)),
            (Ty::U8, Ty::Bool, Op::Cast(x)) if self.ty(x) == Ty::Bool => Some(x),
            (from, _, _) if from.is_float() != ty.is_float() && from.size() == ty.size() => Some(self.make(None, Op::Bits(v), ty)),
            _ => None,
        }
    }
    fn load(&mut self, v: Value, addr: Value, off: i32, ty: Ty) -> Value {
        match self.known_at(addr, off, ty, false) {
            Ok(v) => v,
            Err((addr, off)) => {
                // The linker replaces aligned address words in constant tables.
                // Only bytes outside those words have their final values here.
                if let Op::TableAddr(n) = self.op(addr) && off >= 0 && self.f.tables[n as usize].writable.is_empty() {
                    let table = &self.f.tables[n as usize];
                    let start = off as usize;
                    let end = start + ty.size() as usize;
                    let word = off as u32 & !7;
                    if let Some(bytes) = table.bytes.get(start..end)
                        && end <= word as usize + 8
                        && table.links.binary_search(&word).is_err()
                        && table.funcs.binary_search_by_key(&word, |x| x.0).is_err() {
                        let mut bits = [0; 8];
                        bits[..bytes.len()].copy_from_slice(bytes);
                        // Behind a failing bounds check the bytes may belong
                        // to another field. In particular, a bool has one bit.
                        let bits = u64::from_le_bytes(bits);
                        if mask(ty, bits) == bits { return self.constant(ty, bits, None) }
                    }
                }
                self.keep(v, Op::Load { addr, off });
                if self.mem.is_some() { self.remember(v) }
                v
            }
        }
    }

    fn store(&mut self, v: Value, addr: Value, off: i32, a: Value) {
        // Writing what is there already.
        if self.mem.is_some() && self.known_at(addr, off, self.ty(a), true) == Ok(a) { return }
        // The same bytes from the register they are in, unless an address or a length would no longer be written as one.
        let a = match self.op(a) { Op::Bits(x) if self.f.mixes || self.ty(a) != Ty::Usize && self.ty(x) != Ty::Usize => x, _ => a };
        let (addr, off) = self.flat(addr, off, self.ty(a).size());
        self.keep(v, Op::Store { addr, off, a });
        self.wrote(addr, off as i64, self.ty(a).size() as u64, Some(self.ty(a)), Source::Value(a));
    }
    fn wrote(&mut self, addr: Value, off: i64, size: u64, ty: Option<Ty>, source: Source) {
        let Some(m) = &self.mem else { return };
        let mut p = self.place(m, addr, off, size);
        if let Some(ty) = ty { p = p.of_type(ty) }
        if let Some(m) = &mut self.mem { m.log.push((Write::At(p), source)) }
    }

    fn copy(&mut self, v: Value, to: Value, mut from: Value, size: u32, mut align: u32) {
        if size == 0 || to == from { return }
        if let Some(m) = &self.mem {
            let there = self.place(m, to, 0, size as u64);
            let here = self.place(m, from, 0, size as u64);
            if mem::same(&there, &here) { return }
            // From where it was copied before, if that is still the same.
            let last = m.log.iter().enumerate().rev().take(MAX_LOG).find(|(_, w)| w.0.hits(&here, &m.slots));
            if let Some((i, &(Write::At(w), Source::Copy { from: first, align: known }))) = last && w.base == here.base && w.index == here.index && w.index != Index::Other && w.off == here.off && w.size >= here.size {
                let source = self.place(m, first, 0, size as u64);
                if !m.log[i + 1..].iter().any(|w| w.0.hits(&source, &m.slots)) {
                    if mem::same(&there, &source) { return }
                    if !mem::overlap(&there, &source, &m.slots) {
                        (from, align) = (first, align.min(known));
                    }
                }
            }
        }
        self.keep(v, Op::Copy { to, from, size, align });
        self.wrote(to, 0, size as u64, None, Source::Copy { from, align });
    }

    /// A call only looks at a thing that was copied from another one, and both are still the same: it may look at that one.
    /// In `r = r.mul(&b); r = a.mul(&r);` nobody needs the first copy then.
    fn sources(&mut self, callee: SymId, args: Args) {
        let Some(m) = &self.mem else { return };
        if !self.f.args(args).iter().any(|v| (m.slots.of[v.0 as usize] as usize) < self.f.slots.len()) { return }
        let Some(l) = self.lent.iter().find(|l| l.sym == callee) else { return };
        let looks = |i: usize| l.fixed.iter().find(|p| p.0 as usize == i && i < 32 && l.kept >> i & 1 == 0).map(|p| p.1);
        for i in 0..args.len as usize {
            let Some(size) = looks(i) else { continue };
            for _ in 0..4 {
                let all = self.f.args(args);
                let (a, of) = (all[i], |v: Value| m.slots.of[v.0 as usize]);
                let here = self.place(m, a, 0, size as u64);
                let Base::Slot(d) = here.base else { break };
                if here.index != Index::No || !m.slots.private[d as usize] { break }
                let from = match m.log.iter().enumerate().rev().take(MAX_LOG).find(|(_, w)| w.0.hits(&here, &m.slots)) {
                    Some((at, &(Write::At(w), Source::Copy { from, .. }))) if w.base == here.base && w.index == Index::No && w.off == here.off && w.size >= here.size => {
                        let source = self.place(m, from, 0, size as u64);
                        if m.log[at + 1..].iter().any(|w| w.0.hits(&source, &m.slots)) { break }
                        from
                    }
                    Some((_, (_, Source::Value(_)))) => { let Some(from) = self.copied(m, &here) else { break }; from }
                    _ => break,
                };
                // All of that slot, so that the call does not count as a write to it.
                let Op::SlotAddr(s) = self.op(from) else { break };
                let (slot, old) = (self.f.slots[s.0 as usize], self.f.slots[d as usize]);
                if slot.size != size || slot.align < old.align || !m.slots.private[s.0 as usize] { break }
                // The function may compare addresses: what was one thing stays one, and what was two stays two.
                if all.iter().enumerate().any(|(k, &v)| of(v) == s.0 || of(v) == d && (v != a || looks(k).is_none_or(|n| n > size))) { break }
                // A slot that no call is given may still go to registers. See `lend`.
                if !self.given.get_or_insert_with(|| {
                    let mut given = vec![false; self.f.slots.len()];
                    for n in &self.f.nodes {
                        if let Op::Call { args, .. } = n.op { for a in self.f.args(args) { if let Op::SlotAddr(s) = self.f.node(*a).op { given[s.0 as usize] = true } } }
                    }
                    given
                })[s.0 as usize] { break }
                for v in &mut self.f.pool[args.start as usize..(args.start + args.len) as usize] { if *v == a { *v = from } }
            }
        }
    }

    /// A slot whose first bytes were written to this place number by number, and are still the same. Small structs are copied like that.
    fn copied(&self, m: &Memory, here: &Place) -> Option<Value> {
        let mut left = u128::MAX.checked_shr(128u32.checked_sub(here.size as u32)?)?;
        let mut from: Option<(SlotId, Value)> = None;
        for (w, source) in m.log.iter().rev().take(MAX_LOG).filter(|w| w.0.hits(here, &m.slots)) {
            let (Write::At(w), Source::Value(v)) = (w, *source) else { return None };
            let off = w.off.wrapping_sub(here.off);
            if w.base != here.base || w.index != Index::No || off < 0 || off + w.size as i64 > here.size as i64 { return None }
            let bytes = (1u128 << w.size) - 1 << off;
            // Written again later.
            if left & bytes == 0 { continue }
            let op = self.op(v);
            let Op::Load { addr, off: at } = op else { return None };
            let Op::SlotAddr(s) = self.op(addr) else { return None };
            if left & bytes != bytes || at as i64 != off || from.is_some_and(|f| f.0 != s) { return None }
            let e = self.entry(&op, self.ty(v)).filter(|e| e.v == v)?;
            let p = self.place(m, addr, off, w.size);
            if m.log.len() - e.log as usize > MAX_LOG || m.log[e.log as usize..].iter().any(|w| w.0.hits(&p, &m.slots)) { return None }
            from = Some((s, addr));
            left &= !bytes;
            if left == 0 { return from.map(|f| f.1) }
        }
        None
    }

    // -------------------------------------------- Checks of indexes

    fn bounds(&mut self, v: Value, op: Op, index: Value, len: Value) {
        if self.use_ranges && self.below(index, len, true, &mut 24) { return }
        self.keep(v, op);
        let constant = |w: &Self, v: Value| matches!(w.op(v), Op::Const(_));
        if index == len || !self.use_ranges { return }
        if constant(self, index) || constant(self, len) { self.relate(CmpOp::Lt, index, len, 0) } else {
            (self.compared[index.0 as usize], self.compared[len.0 as usize]) = (true, true);
            self.fact(CmpOp::Lt, index, len, 0);
        }
    }

    /// Is `v` certainly less than `n`, or not greater if not `strict`? Both are
    /// Usize. Looks through known bounds and operations that make a number smaller.
    fn below(&self, v: Value, n: Value, strict: bool, budget: &mut u32) -> bool {
        if *budget == 0 { return false }
        *budget -= 1;
        if self.known(if strict { CmpOp::Lt } else { CmpOp::Le }, v, n) == Some(true) { return true }
        let range = |v: Value| self.range[v.0 as usize];
        let by_parts = match self.op(v) {
            Op::Bin { op: BinOp::Sub, a, b, trap, .. } =>
                (trap || range(a).lo >= range(b).hi || self.known(CmpOp::Ge, a, b) == Some(true)) && self.below(a, n, strict && range(b).lo == 0, budget),
            Op::Bin { op: BinOp::Rem, a, b, .. } | Op::RemUnchecked { a, b } => self.below(b, n, false, budget) || self.below(a, n, strict, budget),
            Op::Bin { op: BinOp::And, a, b, .. } => self.below(a, n, strict, budget) && self.below(b, n, strict, budget),
            Op::Bin { op: BinOp::Shr | BinOp::Div, a, .. } | Op::DivUnchecked { a, .. } => self.below(a, n, strict, budget),
            Op::Select { a, b, .. } => self.below(a, n, strict, budget) && self.below(b, n, strict, budget),
            // j + c < n if j < n - c, where neither side wraps.
            Op::Bin { op: BinOp::Add, a: j, b: c, trap, .. } if trap || range(j).hi + range(c).hi <= Range::of(Ty::Usize).hi =>
                match self.entry(&plain(BinOp::Sub, n, c), Ty::Usize).map(|e| e.v) {
                    Some(m) if range(n).lo >= range(c).hi || matches!(self.op(m), Op::Bin { trap: true, .. }) => self.below(j, m, strict, budget),
                    _ => false,
                },
            _ => false,
        };
        if by_parts { return true }
        let mut i = self.above_heads.get(v.0 as usize).copied().unwrap_or(NONE);
        while i != NONE && *budget > 0 {
            let (_, u, less, next) = self.above[i as usize];
            if u != v && self.below(u, n, strict && !less, budget) { return true }
            i = next;
        }
        false
    }

    /// Set the range of a new node, and what follows for its operands if it
    /// did not panic.
    fn learn(&mut self, v: Value, op: Op, ty: Ty) {
        let mut result = transfer(op, ty, |v| self.range[v.0 as usize], |v| self.f.nodes[v.0 as usize].op);
        if marked(self.f, op, ty).is_some() { result = result.meet(Range::PLACE) }
        let Op::Bin { op: kind, a, b, trap, .. } = op else { return self.define(v, result) };
        if kind == BinOp::Sub && self.compared[a.0 as usize] && self.compared[b.0 as usize] && self.use_ranges {
            let order = self.order_of(a, b);
            let (ra, rb) = (self.range[a.0 as usize], self.range[b.0 as usize]);
            // If a >= b, the difference is not negative.
            if order & 1 == 0 && ra.hi - rb.lo <= Range::of(ty).hi { result = Range { lo: (ra.lo - rb.hi).max((order & 2 == 0) as i128), hi: ra.hi - rb.lo } }
        }
        let middle = if kind == BinOp::Add { self.midpoint(a, b) } else { None };
        if let Some((top, below)) = middle { result = Range { lo: self.range[a.0 as usize].lo, hi: self.range[top.0 as usize].hi - below as i128 } }
        self.define(v, result);
        if let Some((top, true)) = middle { self.fact(CmpOp::Lt, v, top, 1) }
        if !trap { return }
        let (all, bits) = (Range::of(ty), ty.bits() as i128);
        let (ra, rb) = (self.range[a.0 as usize], self.range[b.0 as usize]);
        match kind {
            BinOp::Div | BinOp::Rem if rb.lo == 0 => self.narrow(b, Range { lo: 1, ..rb }),
            BinOp::Shl | BinOp::Shr => self.narrow(b, Range { lo: 0, hi: bits - 1 }),
            BinOp::Add => {
                self.narrow(a, Range { lo: all.lo - rb.hi, hi: all.hi - rb.lo });
                self.narrow(b, Range { lo: all.lo - ra.hi, hi: all.hi - ra.lo });
            }
            BinOp::Sub => {
                self.narrow(a, Range { lo: all.lo + rb.lo, hi: all.hi + rb.hi });
                self.narrow(b, Range { lo: ra.lo - all.hi, hi: ra.hi - all.lo });
            }
            _ => {}
        }
    }

    /// Is a + b the usual middle of a and top, `a + (top - a) / 2`, with
    /// a <= top? Then it lies between them, and is less than top if a is and
    /// something was cut off.
    fn midpoint(&self, a: Value, b: Value) -> Option<(Value, bool)> {
        let (part, cut) = match self.op(b) {
            Op::Bin { op: BinOp::Shr, a: d, b: k, .. } if self.range[k.0 as usize].hi < self.ty(b).bits() as i128 => (d, self.range[k.0 as usize].lo > 0),
            Op::DivUnchecked { a: d, b: k } if self.range[k.0 as usize].lo > 0 => (d, self.range[k.0 as usize].lo > 1),
            _ => return None,
        };
        let Op::Bin { op: BinOp::Sub, a: top, b: low, .. } = self.op(part) else { return None };
        // The difference must be exact, so not negative and not wrapped.
        let order = self.order_of(a, top);
        let ok = low == a && self.range[part.0 as usize].lo >= 0 && self.compared[top.0 as usize] && self.compared[a.0 as usize]
            && self.use_ranges && order & 4 == 0
            && (!self.ty(a).is_signed() || self.range[top.0 as usize].hi - self.range[a.0 as usize].lo <= Range::of(self.ty(a)).hi);
        ok.then_some((top, cut && order & 2 == 0))
    }

    // -------------------------------------------- Rules
    // Each returns the value that replaces the node, or the node to keep.

    fn bin(&mut self, own: Option<Value>, op: BinOp, mut a: Value, mut b: Value, mut trap: bool, loc: Loc, ty: Ty) -> Result<Value, Op> {
        if ty.is_float() { return self.decimal(own, op, ty, a, b, loc) }
        if matches!(op, BinOp::Div | BinOp::Rem) { return self.divide(own, op, a, b, Some(loc), ty) }
        if let (Op::Const(x), Op::Const(y)) = (self.op(a), self.op(b)) {
            // What always panics stays.
            return match interp::bin(op, ty, x, y, trap) {
                Ok(r) => Ok(self.constant(ty, r, None)),
                Err(_) => Err(Op::Bin { op, a, b, trap, loc }),
            };
        }
        let commutes = matches!(op, BinOp::Add | BinOp::Mul | BinOp::And | BinOp::Or | BinOp::Xor);
        let is_const = |w: &Self, v: Value| matches!(w.op(v), Op::Const(_));
        if commutes && (is_const(self, a), a) > (is_const(self, b), b) { std::mem::swap(&mut a, &mut b) }
        let (ra, rb) = (self.range[a.0 as usize], self.range[b.0 as usize]);
        let all = Range::of(ty);
        let bits = ty.bits() as i128;
        if trap {
            trap = match op {
                BinOp::Shl | BinOp::Shr => rb.hi >= bits,
                BinOp::Add | BinOp::Sub | BinOp::Mul => match exact(op, ra, rb) {
                    Some(x) if x.within(all) => false,
                    Some(x) if op == BinOp::Sub && x.hi <= all.hi => self.known(CmpOp::Ge, a, b) != Some(true),
                    _ if op == BinOp::Add => self.midpoint(a, b).is_none() && self.midpoint(b, a).is_none(),
                    _ => true,
                },
                _ => false,
            };
        }
        let keep = Op::Bin { op, a, b, trap, loc };
        let c = self.value(b);
        let ones = if ty.is_signed() { -1 } else { all.hi };
        // The left operand, when it is a harmless operation on a constant.
        let inner = match self.op(a) {
            Op::Bin { op, a: x, b: y, trap: false, .. } => self.value(y).map(|y| (op, x, y)),
            _ => None,
        };
        match (op, c) {
            (BinOp::Add | BinOp::Sub | BinOp::Or | BinOp::Xor | BinOp::Shl | BinOp::Shr, Some(0)) => return Ok(a),
            (BinOp::Mul | BinOp::And, Some(0)) => return Ok(b),
            (BinOp::Mul, Some(1)) => return Ok(a),
            (BinOp::And, Some(c)) if c == ones => return Ok(a),
            (BinOp::Or, Some(c)) if c == ones => return Ok(b),
            (BinOp::Xor, Some(c)) if c == ones => return Ok(self.make(own, Op::Not(a), ty)),
            (BinOp::Sub | BinOp::Xor, None) if a == b => return Ok(self.int(ty, 0)),
            (BinOp::And | BinOp::Or, None) if a == b => return Ok(a),
            _ => {}
        }
        match op {
            BinOp::Add | BinOp::Sub if !trap => {
                if let Some(c) = c {
                    let c = if op == BinOp::Add { c } else { -c };
                    // The sum of constants, as the smaller of two equal amounts.
                    let sum = match inner { Some((BinOp::Add, _, y)) => c + y, Some((BinOp::Sub, _, y)) => c - y, _ => c };
                    let x = match inner { Some((BinOp::Add | BinOp::Sub, x, _)) => x, _ => a };
                    let half = 1i128 << (bits - 1);
                    let sum = (sum + half).rem_euclid(2 * half) - half;
                    let (op2, by) = if sum < 0 && sum != -half { (BinOp::Sub, -sum) } else { (BinOp::Add, sum) };
                    let by = self.int(ty, by);
                    if (op2, x, by) != (op, a, b) { return Ok(self.make(own, plain(op2, x, by), ty)) }
                }
                if op == BinOp::Sub {
                    match (self.op(a), self.op(b)) {
                        (Op::Bin { op: BinOp::Add, a: x, b: y, .. }, _) if y == b => return Ok(x),
                        (Op::Bin { op: BinOp::Add, a: x, b: y, .. }, _) if x == b => return Ok(y),
                        (_, Op::Bin { op: BinOp::Sub, a: x, b: y, .. }) if x == a => return Ok(y),
                        (Op::Const(0), _) if ty.is_signed() => return Ok(self.make(own, Op::Neg { a: b, trap: false, loc }, ty)),
                        (_, Op::Neg { a: y, trap: false, .. }) => return Ok(self.make(own, plain(BinOp::Add, a, y), ty)),
                        _ => {}
                    }
                } else {
                    match (self.op(a), self.op(b)) {
                        (Op::Bin { op: BinOp::Sub, a: x, b: y, .. }, _) if y == b => return Ok(x),
                        (_, Op::Bin { op: BinOp::Sub, a: x, b: y, .. }) if y == a => return Ok(x),
                        (_, Op::Neg { a: y, trap: false, .. }) => return Ok(self.make(own, plain(BinOp::Sub, a, y), ty)),
                        (Op::Neg { a: x, trap: false, .. }, _) => return Ok(self.make(own, plain(BinOp::Sub, b, x), ty)),
                        _ => {}
                    }
                }
            }
            BinOp::Mul if !trap => if let Some(c) = c {
                let scale = match inner { Some((BinOp::Mul, x, y)) => Some((x, y)), Some((BinOp::Shl, x, y)) => Some((x, 1 << y)), _ => None };
                if let Some((x, y)) = scale {
                    let k = self.constant(ty, mask(ty, (c as u64).wrapping_mul(y as u64)), None);
                    return Ok(self.make(own, plain(BinOp::Mul, x, k), ty));
                }
                let m = mask(ty, c as u64);
                if c == -1 { return Ok(self.make(own, Op::Neg { a, trap: false, loc }, ty)) }
                if m.is_power_of_two() {
                    let k = self.int(Ty::U64, m.trailing_zeros() as i128);
                    return Ok(self.make(own, plain(BinOp::Shl, a, k), ty));
                }
            },
            BinOp::And => if let Some(c) = c {
                if let Some((BinOp::And, x, y)) = inner { let k = self.int(ty, c & y); return Ok(self.make(own, plain(op, x, k), ty)) }
                if ra.lo >= 0 && c > 0 && c & (c + 1) == 0 && ra.hi <= c { return Ok(a) }
            },
            BinOp::Or => if let (Some(c), Some((BinOp::Or, x, y))) = (c, inner) { let k = self.int(ty, c | y); return Ok(self.make(own, plain(op, x, k), ty)) },
            BinOp::Xor => if let (Some(c), Some((BinOp::Xor, x, y))) = (c, inner) { let k = self.int(ty, c ^ y); return Ok(self.make(own, plain(op, x, k), ty)) },
            BinOp::Shl | BinOp::Shr if !trap => {
                if let Some(c) = c {
                    let s = c & (bits - 1);
                    if s != c { let k = self.int(Ty::U64, s); return Ok(self.make(own, plain(op, a, k), ty)) }
                    match inner {
                        Some((BinOp::Shl, x, y)) if op == BinOp::Shl => {
                            if y + s >= bits { return Ok(self.int(ty, 0)) }
                            let k = self.int(Ty::U64, y + s);
                            return Ok(self.make(own, plain(op, x, k), ty));
                        }
                        Some((BinOp::Shr, x, y)) if op == BinOp::Shr => {
                            if y + s >= bits && !ty.is_signed() { return Ok(self.int(ty, 0)) }
                            let k = self.int(Ty::U64, (y + s).min(bits - 1));
                            return Ok(self.make(own, plain(op, x, k), ty));
                        }
                        Some((BinOp::Shr, x, y)) if y == s => {
                            let k = self.int(ty, -1 << s);
                            return Ok(self.make(own, plain(BinOp::And, x, k), ty));
                        }
                        Some((BinOp::Shl, x, y)) if y == s && !ty.is_signed() => {
                            let k = self.int(ty, all.hi >> s);
                            return Ok(self.make(own, plain(BinOp::And, x, k), ty));
                        }
                        Some((BinOp::Mul, x, y)) if op == BinOp::Shl => {
                            let k = self.constant(ty, mask(ty, (y as u64) << s), None);
                            return Ok(self.make(own, plain(BinOp::Mul, x, k), ty));
                        }
                        _ => {}
                    }
                } else if matches!(self.op(a), Op::Const(0)) {
                    return Ok(a);
                } else if let Op::Bin { op: BinOp::And, a: n, b: m, .. } = self.op(b) && self.value(m).is_some_and(|m| m & (bits - 1) == bits - 1) {
                    // The shift takes the amount modulo the width by itself.
                    return Ok(self.make(own, plain(op, a, n), ty));
                }
            }
            _ => {}
        }
        Err(keep)
    }

    /// Only what gives the same bits for every number, infinity and zero.
    fn decimal(&mut self, own: Option<Value>, op: BinOp, ty: Ty, mut a: Value, mut b: Value, loc: Loc) -> Result<Value, Op> {
        let single = ty == Ty::F32;
        let bits_of = |w: &Self, v: Value| if let Op::Const(c) = w.op(v) { Some(c) } else { None };
        if let (Some(x), Some(y)) = (bits_of(self, a), bits_of(self, b)) && let Ok(r) = interp::bin(op, ty, x, y, false) {
            return Ok(self.constant(ty, r, None));
        }
        if matches!(op, BinOp::Add | BinOp::Mul) && (bits_of(self, a).is_some(), a) > (bits_of(self, b).is_some(), b) { std::mem::swap(&mut a, &mut b) }
        let c = bits_of(self, b).map(|x| if single { f32::from_bits(x as u32) as f64 } else { f64::from_bits(x) });
        let negative = |w: &Self, v: Value| if let Op::Neg { a, .. } = w.op(v) { Some(a) } else { None };
        let keep = Op::Bin { op, a, b, trap: false, loc };
        match (op, c) {
            // x + 0 is 0 for -0, but x + -0 and x - 0 are x.
            (BinOp::Add, Some(0.0)) if c.is_some_and(|c| c.is_sign_negative()) => return Ok(a),
            (BinOp::Sub, Some(0.0)) if c.is_some_and(|c| c.is_sign_positive()) => return Ok(a),
            (BinOp::Mul | BinOp::Div, Some(1.0)) => return Ok(a),
            (BinOp::Mul | BinOp::Div, Some(-1.0)) => return Ok(self.make(own, Op::Neg { a, trap: false, loc }, ty)),
            (BinOp::Mul, Some(2.0)) => return Ok(self.make(own, plain(BinOp::Add, a, a), ty)),
            // The reciprocal of a power of two is exact, so both round the same number.
            (BinOp::Div, Some(c)) if !single && c.is_normal() && c.to_bits() << 12 == 0 && (1.0 / c).is_normal() => {
                let k = self.constant(ty, (1.0 / c).to_bits(), None);
                return Ok(self.make(own, plain(BinOp::Mul, a, k), ty));
            }
            (BinOp::Div, Some(c)) if single && (c as f32).is_normal() && (c as f32).to_bits() << 9 == 0 && (1.0f32 / (c as f32)).is_normal() => {
                let k = self.constant(ty, (1.0f32 / (c as f32)).to_bits() as u64, None);
                return Ok(self.make(own, plain(BinOp::Mul, a, k), ty));
            }
            _ => {}
        }
        match (op, negative(self, a), negative(self, b)) {
            (BinOp::Add, _, Some(y)) => Ok(self.make(own, plain(BinOp::Sub, a, y), ty)),
            (BinOp::Add, Some(x), _) => Ok(self.make(own, plain(BinOp::Sub, b, x), ty)),
            (BinOp::Sub, _, Some(y)) => Ok(self.make(own, plain(BinOp::Add, a, y), ty)),
            (BinOp::Mul | BinOp::Div, Some(x), Some(y)) => Ok(self.make(own, plain(op, x, y), ty)),
            _ => Err(keep),
        }
    }

    fn compare_decimals(&mut self, op: CmpOp, a: Value, b: Value) -> Result<Value, Op> {
        let ty = self.ty(a);
        match (self.op(a), self.op(b)) {
            (Op::Const(x), Op::Const(y)) => return Ok(self.int(Ty::Bool, interp::cmp(op, ty, x, y) as i128)),
            (Op::Const(_), _) => return Err(Op::Cmp { op: swap(op), a: b, b: a }),
            (_, Op::Const(_)) => return Err(Op::Cmp { op, a, b }),
            _ => {}
        }
        // Equal to itself is what is not NaN.
        if a == b { match op {
            CmpOp::Lt | CmpOp::Gt => return Ok(self.int(Ty::Bool, 0)),
            CmpOp::Le | CmpOp::Ge => return Err(Op::Cmp { op: CmpOp::Eq, a, b }),
            _ => {}
        } }
        let turn = matches!(op, CmpOp::Gt | CmpOp::Ge) || matches!(op, CmpOp::Eq | CmpOp::Ne) && a > b;
        Err(if turn { Op::Cmp { op: swap(op), a: b, b: a } } else { Op::Cmp { op, a, b } })
    }

    /// `check` is the location to blame, or None if the division is known to be safe.
    fn divide(&mut self, own: Option<Value>, op: BinOp, a: Value, b: Value, mut check: Option<Loc>, ty: Ty) -> Result<Value, Op> {
        let div = op == BinOp::Div;
        let min = Range::of(ty).lo;
        if let (Op::Const(x), Op::Const(y)) = (self.op(a), self.op(b)) && let Ok(r) = interp::bin(op, ty, x, y, true) {
            return Ok(self.constant(ty, r, None));
        }
        let (ra, rb) = (self.range[a.0 as usize], self.range[b.0 as usize]);
        let fits = !ty.is_signed() || ra.lo > min || rb.lo > -1 || rb.hi < -1;
        if check.is_some() {
            let twin = if div { Op::RemUnchecked { a, b } } else { Op::DivUnchecked { a, b } };
            if (rb.lo > 0 || rb.hi < 0) && fits || self.find(&twin, ty).is_some() { check = None }
        }
        if let Some(loc) = check { return Err(Op::Bin { op, a, b, trap: true, loc }) }
        let c = self.value(b);
        if a == b || c == Some(1) { return Ok(if div && c == Some(1) { a } else { self.int(ty, div as i128) }) }
        if c == Some(-1) && ty.is_signed() { return Ok(if div { self.make(own, Op::Neg { a, trap: false, loc: FREE }, ty) } else { self.int(ty, 0) }) }
        if matches!(self.op(a), Op::Const(0)) { return Ok(a) }
        if ra.lo >= 0 && rb.lo >= 0 && ra.hi < rb.lo { return Ok(if div { self.int(ty, 0) } else { a }) }
        if let Some(c) = c.filter(|&c| c > 0) {
            if c & (c - 1) == 0 && ra.lo >= 0 {
                let (op, k) = if div { (BinOp::Shr, self.int(Ty::U64, c.trailing_zeros() as i128)) } else { (BinOp::And, self.int(ty, c - 1)) };
                return Ok(self.make(own, plain(op, a, k), ty));
            }
            if div && let Op::DivUnchecked { a: x, b: y } = self.op(a) && let Some(y) = self.value(y) && y > 0 && y <= Range::of(ty).hi / c {
                let k = self.int(ty, y * c);
                return Ok(self.make(own, Op::DivUnchecked { a: x, b: k }, ty));
            }
        }
        Err(if div { Op::DivUnchecked { a, b } } else { Op::RemUnchecked { a, b } })
    }

    fn compare(&mut self, own: Option<Value>, mut op: CmpOp, mut a: Value, mut b: Value) -> Result<Value, Op> {
        if self.ty(a).is_float() { return self.compare_decimals(op, a, b) }
        let is_const = |w: &Self, v: Value| matches!(w.op(v), Op::Const(_));
        if (is_const(self, a), a) > (is_const(self, b), b) && (is_const(self, a) || matches!(op, CmpOp::Eq | CmpOp::Ne)) {
            std::mem::swap(&mut a, &mut b);
            op = swap(op);
        }
        if let Some(r) = self.known(op, a, b) { return Ok(self.int(Ty::Bool, r as i128)) }
        let ty = self.ty(a);
        // That they are addresses has said all it can.
        if let (x, y) = (self.bare(a), self.bare(b)) && (x, y) != (a, b) { return Ok(self.make(own, Op::Cmp { op, a: x, b: y }, Ty::Bool)) }
        let ra = self.range[a.0 as usize];
        let equality = matches!(op, CmpOp::Eq | CmpOp::Ne);
        // Extensions do not change the order.
        if let (Op::Cast(x), Op::Cast(y)) = (self.op(a), self.op(b)) && self.ty(x) == self.ty(y)
            && self.range[x.0 as usize].within(Range::of(ty)) && self.range[y.0 as usize].within(Range::of(ty)) {
            return Ok(self.make(own, Op::Cmp { op, a: x, b: y }, Ty::Bool));
        }
        let Some(c) = self.value(b) else {
            return match op {
                CmpOp::Gt => Err(Op::Cmp { op: CmpOp::Lt, a: b, b: a }),
                CmpOp::Ge => Err(Op::Cmp { op: CmpOp::Le, a: b, b: a }),
                _ => Err(Op::Cmp { op, a, b }),
            };
        };
        // Match the three possible signs directly against the operands.
        if equality && let Some((x, y, _)) = ordering(self.f, a) {
            let test = if c == 0 { CmpOp::Eq }
                else if c == 1 { CmpOp::Gt }
                else if c == wide(ty, mask(ty, u64::MAX)) { CmpOp::Lt }
                else { return Ok(self.int(Ty::Bool, (op == CmpOp::Ne) as i128)) };
            let op = if op == CmpOp::Eq { test } else { invert(test) };
            return Ok(self.make(own, Op::Cmp { op, a: x, b: y }, Ty::Bool));
        }
        // Ranges have decided the cases where c + 1 does not exist.
        let (op, c) = match op { CmpOp::Le => (CmpOp::Lt, c + 1), CmpOp::Gt => (CmpOp::Ge, c + 1), _ => (op, c) };
        let (op, c) = match op {
            CmpOp::Lt if ra.lo == c - 1 => (CmpOp::Eq, c - 1),
            CmpOp::Ge if ra.lo == c - 1 => (CmpOp::Ne, c - 1),
            _ => (op, c),
        };
        let equality = equality || matches!(op, CmpOp::Eq | CmpOp::Ne);
        if ty == Ty::Bool {
            return Ok(if (op == CmpOp::Eq) == (c == 1) { a } else { self.make(own, Op::Not(a), Ty::Bool) });
        }
        if let Op::Cast(x) = self.op(a) && self.range[x.0 as usize].within(Range::of(ty)) {
            let from = self.ty(x);
            if from == Ty::Bool && equality && (c == 0 || c == 1) { return Ok(if (op == CmpOp::Eq) == (c == 1) { x } else { self.make(own, Op::Not(x), Ty::Bool) }) }
            // The ends of the source type were decided by ranges, except where
            // `c` is one past the end.
            if Range::one(c).within(Range::of(from)) {
                let k = self.int(from, c);
                return Ok(self.make(own, Op::Cmp { op, a: x, b: k }, Ty::Bool));
            }
        }
        if equality {
            let wrap = |v: i128| wide(ty, mask(ty, v as u64));
            let same = |w: &mut Self, x: Value, c: i128| { let k = w.int(ty, c); w.make(own, Op::Cmp { op, a: x, b: k }, Ty::Bool) };
            match self.op(a) {
                Op::Bin { op: inner @ (BinOp::Add | BinOp::Sub | BinOp::Xor | BinOp::And), a: x, b: y, trap: false, .. } => match (inner, self.value(y)) {
                    (BinOp::And, Some(y)) if y == c && mask(ty, y as u64).is_power_of_two() => {
                        let k = self.int(ty, 0);
                        return Ok(self.make(own, Op::Cmp { op: invert(op), a, b: k }, Ty::Bool));
                    }
                    _ if self.passed_on(a) => {}
                    (BinOp::Add, Some(y)) => return Ok(same(self, x, wrap(c - y))),
                    (BinOp::Sub, Some(y)) => return Ok(same(self, x, wrap(c + y))),
                    (BinOp::Xor, Some(y)) => return Ok(same(self, x, wrap(c ^ y))),
                    (BinOp::Sub | BinOp::Xor, None) if c == 0 => return Ok(self.make(own, Op::Cmp { op, a: x, b: y }, Ty::Bool)),
                    _ => {}
                },
                Op::Not(x) => return Ok(same(self, x, wrap(!c))),
                Op::Neg { a: x, trap: false, .. } => return Ok(same(self, x, wrap(-c))),
                // The sign of a remainder matters only when it is not zero.
                Op::RemUnchecked { a: x, b: y } if ty.is_signed() => if let Some(y) = self.value(y) && y > 0 && y & (y - 1) == 0 && c >= 0 && c < y {
                    let m = self.int(ty, if c == 0 { y - 1 } else { y - 1 | Range::of(ty).lo });
                    let low = self.make(None, plain(BinOp::And, x, m), ty);
                    return Ok(same(self, low, c));
                },
                Op::Select { cond, a: x, b: y } => if let (Some(x), Some(y)) = (self.value(x), self.value(y)) && (x == c) != (y == c) {
                    return Ok(if (x == c) == (op == CmpOp::Eq) { cond } else { self.make(own, Op::Not(cond), Ty::Bool) });
                },
                _ => {}
            }
        }
        let k = self.int(ty, c);
        Err(Op::Cmp { op, a, b: k })
    }

    /// Is `v` an argument of the current block's successors? Then comparing it
    /// is better than comparing what it was made from, which could end here.
    fn passed_on(&self, v: Value) -> bool {
        self.f.blocks[self.at].term.edges().any(|e| e.args.iter().any(|&a| resolve(&self.rep, a) == v))
    }

    /// `x as ty` made of several casts. One that changes nothing goes away, and is not taken for a mark.
    fn recast(&mut self, own: Option<Value>, x: Value, ty: Ty) -> Value { if self.ty(x) == ty { x } else { self.make(own, Op::Cast(x), ty) } }
    fn cast(&mut self, own: Option<Value>, a: Value, ty: Ty) -> Result<Value, Op> {
        let from = self.ty(a);
        if from == ty { return if ty != Ty::Usize || !self.use_ranges || self.range[a.0 as usize].within(Range::PLACE) { Ok(a) } else { Err(Op::Cast(a)) } }
        match self.op(a) {
            Op::Const(c) => return Ok(self.constant(ty, interp::cast(from, ty, c), None)),
            Op::Cast(x) if self.ty(x).is_float() || from.is_float() || ty.is_float() => {
                // Each step must keep the number: the first into integers or
                // into floats, which are exact this far, and the last, which saturates.
                let exact = match from {
                    Ty::F64 => Range { lo: -(1 << 53), hi: 1 << 53 },
                    Ty::F32 => Range { lo: -(1 << 24), hi: 1 << 24 },
                    _ => Range::of(from),
                };
                let r = self.range[x.0 as usize];
                let same = self.ty(x).is_int() && r.within(exact) && (ty.is_float() || r.within(Range::of(ty)));
                return if same { Ok(self.recast(own, x, ty)) } else { Err(Op::Cast(a)) };
            }
            Op::Cast(x) if from.bits() >= ty.bits() || self.range[x.0 as usize].within(Range::of(from)) => return Ok(self.recast(own, x, ty)),
            // Cutting off bits that a mask leaves alone.
            Op::Bin { op: BinOp::And, a: x, b: m, .. } if from.bits() > ty.bits() && matches!(self.op(m), Op::Const(m) if mask(ty, m) == mask(ty, !0)) =>
                return Ok(self.recast(own, x, ty)),
            _ => {}
        }
        Err(Op::Cast(a))
    }

    fn select(&mut self, own: Option<Value>, cond: Value, a: Value, b: Value, ty: Ty) -> Result<Value, Op> {
        if a == b { return Ok(a) }
        if let Op::Const(c) = self.op(cond) { return Ok(if c != 0 { a } else { b }) }
        if let Op::Not(c) = self.op(cond) { return Ok(self.make(own, Op::Select { cond: c, a: b, b: a }, ty)) }
        match (self.op(a), self.op(b)) {
            _ if ty.is_float() => {}
            (Op::Const(1), Op::Const(0)) => return Ok(if ty == Ty::Bool { cond } else { self.make(own, Op::Cast(cond), ty) }),
            (Op::Const(0), Op::Const(1)) => {
                let n = self.make(None, Op::Not(cond), Ty::Bool);
                return Ok(if ty == Ty::Bool { n } else { self.make(own, Op::Cast(n), ty) });
            }
            (Op::Const(1), _) if ty == Ty::Bool => return Ok(self.make(own, plain(BinOp::Or, cond, b), ty)),
            (_, Op::Const(0)) if ty == Ty::Bool => return Ok(self.make(own, plain(BinOp::And, cond, a), ty)),
            (Op::Const(0), _) if ty == Ty::Bool => {
                let n = self.make(None, Op::Not(cond), ty);
                return Ok(self.make(own, plain(BinOp::And, n, b), ty));
            }
            (_, Op::Const(1)) if ty == Ty::Bool => {
                let n = self.make(None, Op::Not(cond), ty);
                return Ok(self.make(own, plain(BinOp::Or, n, a), ty));
            }
            _ => {}
        }
        Err(Op::Select { cond, a, b })
    }
}
