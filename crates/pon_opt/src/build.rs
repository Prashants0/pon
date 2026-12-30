//! SSA construction from mutable locals, after Braun et al., "Simple and
//! Efficient Construction of Static Single Assignment Form".
//!
//! Blocks are visited in reverse postorder, so at a join whose predecessors
//! are all done a local's value is looked up at once, and a block parameter is
//! made only if the predecessors disagree. A block entered from below (a loop
//! header) gets parameters first and their arguments at the end; those that
//! turn out to be copies are then removed.
//!
//! Two transformations happen here because values are still local to a block,
//! which makes copying code trivial:
//! - Inlining: the callee's blocks are built in place of the call.
//! - Loop rotation: jumps back to a loop's exit test go to a copy of the test,
//!   so the original runs once, before the loop.
//! - Tail recursion: `return f(..)` in `f` itself becomes a jump to the start.
//!   So does `return x + f(..)` when the addition wraps (or a multiplication),
//!   with the sum so far in an extra local.
use crate::cfg::{Defs, Joins, NONE, identity, rewrite};
use crate::inline::{CALL, Inliner, after_panics, weight};
use crate::mem::Lent;
use pon_ir::{BinOp, BitOp, CFn, Inst, IrFn, Slot, SlotId, SymId, Table, Ty};
use pon_ssa::{Args, Block, BlockId, Edge, Func, Loc, Node, Op, Term, Value};
use std::cell::RefCell;
use std::sync::Arc;

const PLAN_CAP: usize = 65536;

#[derive(Default)]
struct PlanBuf {
    raw_from: Vec<u32>,
    raw_succ: Vec<[u32; 2]>,
    back: Vec<[bool; 2]>,
    state: Vec<u8>,
    rpo: Vec<u32>,
    stack: Vec<(u32, u32)>,
    place: Vec<u32>,
    from: Vec<u32>,
    succ: Vec<[u32; 2]>,
    pred_start: Vec<u32>,
    preds: Vec<(u32, u32)>,
    header: Vec<bool>,
    begin: Vec<u32>,
    end: Vec<u32>,
    defs_buf: Vec<Value>,
    vals: Vec<Value>,
    open: Vec<(u32, u32, Value)>,
    args: Vec<(u32, Value)>,
}

thread_local! {
    static PLAN_POOL: RefCell<Vec<PlanBuf>> = const { RefCell::new(Vec::new()) };
}

/// Heaviest exit test that is copied.
const MAX_ROTATE: u32 = 12;
/// Joins looked through recursively.
const MAX_NEST: u32 = 200;
/// With more blocks than this, `Skip` pays.
const LONG: usize = 64;
const NO: Value = Value(NONE);

/// A block that ends by returning what a call of the same function returns.
pub struct Tail { block: u32, call: u32, more: Option<(BinOp, pon_ir::Value)> }

/// Is the address of a slot used for more than reading and writing it here?
/// Then the next call could use a slot that a loop would have made its own.
fn slots_leave(ir: &IrFn) -> bool {
    if ir.slots.is_empty() { return false }
    let mut of = vec![false; ir.insts.len()];
    let mut leave = false;
    for (i, inst) in ir.insts.iter().enumerate() {
        let of_ = |v: &pon_ir::Value| of[v.0 as usize];
        match inst {
            Inst::SlotAddr(_) => of[i] = true,
            Inst::Bin { op: BinOp::Add | BinOp::Sub, a, b, .. } => of[i] = of_(a) || of_(b),
            Inst::Set(_, a) | Inst::Store { a, .. } | Inst::Not { a, .. } | Inst::Cast { a, .. } | Inst::Bit { a, .. } => leave |= of_(a),
            Inst::Bin { a, b, .. } | Inst::Cmp { a, b, .. } | Inst::Rotate { a, b, .. } | Inst::MulHi { a, b, .. } => leave |= of_(a) || of_(b),
            Inst::Call { args, .. } | Inst::CallAt { args, .. } => leave |= args.iter().any(of_),
            Inst::Atomic { args, .. } | Inst::CallC { args, .. } => leave |= args.iter().any(of_),
            _ => {}
        }
    }
    leave || ir.blocks.iter().any(|b| matches!(b.term, pon_ir::Term::Return(Some(v)) if of[v.0 as usize]))
}

/// Find tail calls. Those with something to add must all agree on the operation.
pub fn tails(ir: &IrFn, checks: bool) -> Vec<Tail> {
    let mut out: Vec<Tail> = vec![];
    for (b, bl) in ir.blocks.iter().enumerate() {
        let pon_ir::Term::Return(v) = bl.term else { continue };
        if bl.start == bl.end { continue }
        let last = bl.end - 1;
        let is_call = |i: u32| matches!(&ir.insts[i as usize], Inst::Call { callee, .. } if *callee == ir.sym);
        if is_call(last) && v.is_none_or(|v| v.0 == last) { out.push(Tail { block: b as u32, call: last, more: None }); continue }
        if last == bl.start || !is_call(last - 1) || v.is_none_or(|v| v.0 != last) { continue }
        let Inst::Bin { op: op @ (BinOp::Add | BinOp::Mul), ty, a, b: c, trap, .. } = ir.insts[last as usize] else { continue };
        // Sums of decimals depend on the order.
        if ty.is_float() || trap && checks || (a.0 == last - 1) == (c.0 == last - 1) { continue }
        if out.iter().any(|t| t.more.is_some_and(|m| m.0 != op)) { continue }
        out.push(Tail { block: b as u32, call: last - 1, more: Some((op, if a.0 == last - 1 { c } else { a })) });
    }
    if !out.is_empty() && slots_leave(ir) { return vec![] }
    out
}

struct Build<'a, 'b> {
    inl: Inliner<'a, 'b>,
    checks: bool,
    rotate: bool,
    tail: bool,
    nodes: Vec<Node>,
    pool: Vec<Value>,
    blocks: Vec<Block>,
    /// Inlining or cutting off a block can invalidate the plan's reverse postorder.
    changed_cfg: bool,
    joins: Joins,
    raw_access: bool,
    slots: Vec<Slot>,
    mixes: bool,
    strs: Vec<String>,
    tables: Vec<Arc<Table>>,
    /// Per function: its strings' numbers in `strs`.
    str_maps: Vec<(SymId, Vec<u32>)>,
    /// Constants standing for locals that are read before they are set, which
    /// the front end rules out.
    undefined: Vec<Value>,
}

/// For large functions: where a local can be read without looking at every
/// block on the way, because none of them sets it.
struct Skip {
    idom: Vec<u32>,
    /// A dominator further up, such that following these and `idom` reaches
    /// any dominator in a number of steps logarithmic in its distance.
    jump: Vec<u32>,
    /// No path from a block's dominator to the block passes one after this.
    last: Vec<u32>,
    /// Per local, the blocks that set it, in order.
    start: Vec<u32>,
    sets: Vec<u32>,
}
impl Skip {
    fn new(ir: &IrFn, tails: &[Tail], from: &[u32], succ: &[[u32; 2]], width: usize) -> Skip {
        let m = from.len();
        let edges = || succ.iter().enumerate().flat_map(|(b, s)| (0..2).filter(|&i| s[i] != NONE).map(move |i| (b * 2 + i, s[i] as usize)));
        let idom = std::mem::take(&mut crate::cfg::Dom::new(m, &crate::cfg::Preds::from_edges(m, edges)).idom);
        let mut source: Vec<u32> = (0..m as u32).collect();
        for (e, to) in edges() { source[to] = source[to].max(e as u32 / 2) }
        let (mut jump, mut depth) = (vec![0u32; m], vec![0u32; m]);
        for b in 1..m {
            let d = idom[b] as usize;
            let j = jump[d] as usize;
            depth[b] = depth[d] + 1;
            jump[b] = if depth[d] - depth[j] == depth[j] - depth[jump[j] as usize] { jump[j] } else { d as u32 };
        }
        // Blocks from which too much would have to be looked at skip nothing.
        let mut budget = m * 8;
        let last = (0..m).map(|b| {
            let (mut t, mut last) = (idom[b] as usize + 1, b);
            while t <= last {
                if budget == 0 { return NONE }
                budget -= 1;
                last = last.max(source[t] as usize);
                t += 1;
            }
            last as u32
        }).collect();
        let mut sets: Vec<(u32, u32)> = vec![];
        for (at, &b) in from.iter().enumerate().filter(|b| *b.1 != NONE) {
            let bl = &ir.blocks[b as usize];
            sets.extend(ir.insts[bl.start as usize..bl.end as usize].iter().filter_map(|i| if let Inst::Set(l, _) = i { Some((l.0, at as u32)) } else { None }));
            if tails.iter().any(|t| t.block == b) { sets.extend((0..ir.param_count).chain([width as u32 - 1]).map(|l| (l, at as u32))) }
        }
        let mut start = vec![0u32; width + 2];
        for s in &sets { start[s.0 as usize + 2] += 1 }
        for i in 2..width + 2 { start[i] += start[i - 1] }
        let mut list = vec![0; sets.len()];
        for (l, at) in sets {
            list[start[l as usize + 1] as usize] = at;
            start[l as usize + 1] += 1;
        }
        Skip { idom, jump, last, start, sets: list }
    }
    /// A dominator of `b` at whose end `l` has the same value.
    fn over(&self, b: u32, l: u32) -> Option<u32> {
        let sets = &self.sets[self.start[l as usize] as usize..self.start[l as usize + 1] as usize];
        // Dominators come first, so nothing after the last set is in the way.
        let end = sets.last().copied().unwrap_or(0);
        let mut a = b;
        while a > end && self.idom[a as usize] >= end { a = if self.jump[a as usize] >= end { self.jump[a as usize] } else { self.idom[a as usize] } }
        if a != b { return Some(a) }
        let (d, last) = (self.idom[b as usize], self.last[b as usize]);
        if b == 0 || last == NONE { return None }
        let next = sets.partition_point(|&s| s <= d);
        (next == sets.len() || sets[next] > last).then_some(d)
    }
}

/// One function body being built. Blocks are numbered in reverse postorder.
struct Frame<'a> {
    ir: &'a IrFn,
    tails: Vec<Tail>,
    /// Of the locals, and of one more for what tail calls have left to add.
    defs: Defs,
    /// The block in `ir` that each block copies, or NONE for an empty entry.
    from: Vec<u32>,
    succ: Vec<[u32; 2]>,
    pred_start: Vec<u32>,
    /// (block, side)
    preds: Vec<(u32, u32)>,
    /// Entered from a block that is not before it.
    header: Vec<bool>,
    /// Blocks of `Build::blocks` in which each block begins and ends.
    begin: Vec<u32>,
    end: Vec<u32>,
    /// For calls with a Landing whose body is here instead: the block, in order, and the one that all panics in it go to.
    pads: Vec<(u32, u32)>,
    skip: Option<Skip>,
    /// Header parameters without arguments so far: (block, local, value).
    open: Vec<(u32, u32, Value)>,
}

impl Frame<'_> {
    fn ty(&self, l: u32) -> Ty { self.ir.locals.get(l as usize).copied().unwrap_or(self.ir.ret) }
    fn preds_of(&self, b: u32) -> std::ops::Range<usize> { self.pred_start[b as usize] as usize..self.pred_start[b as usize + 1] as usize }
}

fn targets(t: &pon_ir::Term) -> [u32; 2] {
    match t {
        pon_ir::Term::Jump(b) => [b.0, NONE],
        pon_ir::Term::Branch { then, els, .. } => [then.0, els.0],
        _ => [NONE, NONE],
    }
}

/// Reverse postorder from `entry`. Marks edges to a block that is still being
/// visited, which includes every edge back to a loop header.
fn search(succ: &[[u32; 2]], entry: u32, back: &mut Vec<[bool; 2]>, state: &mut Vec<u8>, out: &mut Vec<u32>, stack: &mut Vec<(u32, u32)>) {
    state.clear();
    state.resize(succ.len(), 0u8);
    out.clear();
    stack.clear();
    stack.push((entry, 2u32));
    state[entry as usize] = 1;
    while let Some((b, left)) = stack.last_mut() {
        let at = *b as usize;
        if *left == 0 { out.push(*b); state[at] = 2; stack.pop(); continue }
        *left -= 1;
        let side = *left as usize;
        let to = succ[at][side];
        if to == NONE { continue }
        match state[to as usize] {
            0 => { state[to as usize] = 1; stack.push((to, 2)) }
            1 => back[at][side] = true,
            _ => {}
        }
    }
    out.reverse();
}

/// Is `b` a loop's exit test at the top of the loop, and small enough to copy?
fn rotatable(ir: &IrFn, b: u32, tails: &[Tail]) -> bool {
    let bl = &ir.blocks[b as usize];
    let pon_ir::Term::Branch { then, els, .. } = bl.term else { return false };
    let depth = |b: pon_ir::BlockId| ir.blocks[b.0 as usize].loop_depth;
    let (stay, leave) = match (depth(then) < bl.loop_depth, depth(els) < bl.loop_depth) {
        (true, false) => (els, then),
        (false, true) => (then, els),
        // The loop that tail calls make of the whole function.
        _ if b == 0 && !tails.is_empty() => {
            let ends = |b: pon_ir::BlockId| matches!(ir.blocks[b.0 as usize].term, pon_ir::Term::Return(_)) && tails.iter().all(|t| t.block != b.0);
            match (ends(then), ends(els)) { (true, false) => (els, then), (false, true) => (then, els), _ => return false }
        }
        _ => return false,
    };
    // A failing assertion is not how a loop ends.
    if matches!(ir.blocks[leave.0 as usize].term, pon_ir::Term::Panic { .. } | pon_ir::Term::Unreachable) { return false }
    // Already at the bottom.
    let s = &ir.blocks[stay.0 as usize];
    if stay.0 == b || s.start == s.end && matches!(s.term, pon_ir::Term::Jump(t) if t.0 == b) { return false }
    let mut total = 0;
    for i in &ir.insts[bl.start as usize..bl.end as usize] {
        if weight(i) >= CALL { return false }
        total += weight(i);
        if total > MAX_ROTATE { return false }
    }
    true
}

pub fn build<'a>(f: &'a IrFn, body: &dyn Fn(SymId) -> Option<&'a IrFn>, uses: Option<&dyn Fn(SymId) -> crate::Use>, known: Option<&dyn crate::Known>, checks: bool, inline: bool, rotate: bool, tail: bool) -> (Func, Vec<SymId>, Vec<(SymId, crate::Size)>, Vec<Lent>) {
    let size = f.insts.len();
    let mut b = Build {
        inl: Inliner::new(f, body, uses, known, inline, tail.then_some(checks)), checks, rotate, tail,
        nodes: Vec::with_capacity(size + size / 2), pool: vec![],
        blocks: Vec::with_capacity(f.blocks.len() + 4), changed_cfg: false,
        joins: Joins::take(), raw_access: false, slots: vec![], mixes: false, strs: vec![], tables: vec![], str_maps: vec![], undefined: vec![],
    };
    let entry = b.block();
    let params: Vec<Value> = f.locals[..f.param_count as usize].iter().map(|&ty| b.node(Op::Param, ty)).collect();
    b.frame(f, &params, entry, 0, None, None);
    b.blocks[0].params = params;
    b.finish(f)
}

impl Frame<'_> {
    /// Which edge of the function being built leaves block `b` on that side.
    fn edge(&self, b: u32, side: u32) -> u32 {
        match self.pads.binary_search_by_key(&b, |p| p.0) {
            Ok(i) => if side == 0 { self.pads[i].1 * 2 } else { self.end[b as usize] * 2 },
            Err(_) => self.end[b as usize] * 2 + side,
        }
    }
}

impl<'a> Build<'a, '_> {
    /// If what `cur` ends with panics, go to `pad`. Returns the block that follows otherwise.
    fn land(&mut self, cur: u32, pad: u32) -> u32 {
        let (cond, next) = (self.node(Op::CallC { f: CFn::Landing, args: Args { start: 0, len: 0 } }, Ty::Bool), self.block());
        let edge = |to| Edge { to: BlockId(to), args: vec![] };
        let bl = &mut self.blocks[cur as usize];
        bl.nodes.push(cond);
        bl.term = Term::Branch { cond, then: edge(pad), els: edge(next) };
        self.changed_cfg = true;
        next
    }
    /// A Landing is for all in its block that can panic, so what comes next needs a block without anything like that.
    fn alone(&mut self, cur: u32) -> u32 {
        if !self.blocks[cur as usize].nodes.iter().any(|v| self.panics(*v)) { return cur }
        let next = self.block();
        self.blocks[cur as usize].term = Term::Jump(Edge { to: BlockId(next), args: vec![] });
        self.changed_cfg = true;
        next
    }
    fn panics(&self, v: Value) -> bool {
        let Node { op, ty } = self.nodes[v.0 as usize];
        if let Op::Bin { op: BinOp::Div | BinOp::Rem, b, .. } = op && let Op::Const(c) = self.nodes[b.0 as usize].op && c != 0 && !ty.is_signed() { return false }
        op.can_panic(ty)
    }
    fn block(&mut self) -> u32 {
        self.blocks.push(Block { params: vec![], nodes: vec![], term: Term::Unreachable, loop_depth: 0 });
        self.blocks.len() as u32 - 1
    }
    fn node(&mut self, op: Op, ty: Ty) -> Value {
        self.nodes.push(Node { op, ty });
        Value(self.nodes.len() as u32 - 1)
    }

    fn string(&mut self, ir: &IrFn, n: u32) -> u32 {
        let i = match self.str_maps.iter().position(|m| m.0 == ir.sym) {
            Some(i) => i,
            None => { self.str_maps.push((ir.sym, vec![NONE; ir.strs.len()])); self.str_maps.len() - 1 }
        };
        let slot = &mut self.str_maps[i].1[n as usize];
        if *slot == NONE {
            *slot = self.strs.len() as u32;
            self.strs.push(ir.strs[n as usize].clone());
        }
        *slot
    }

    fn plan(&mut self, ir: &'a IrFn, cur: u32, mut pb: PlanBuf) -> (Frame<'a>, PlanBuf) {
        let n = ir.blocks.len();
        let width = ir.locals.len() + 1;
        let tails = if self.tail { tails(ir, self.checks) } else { vec![] };
        if n == 1 && tails.is_empty() && !targets(&ir.blocks[0].term).contains(&0) {
            pb.from.clear(); pb.from.push(0);
            pb.succ.clear(); pb.succ.push([NONE, NONE]);
            pb.pred_start.clear(); pb.pred_start.resize(3, 0);
            pb.preds.clear();
            pb.header.clear(); pb.header.push(false);
            pb.begin.clear(); pb.begin.push(cur);
            pb.end.clear(); pb.end.push(NONE);
            let defs = Defs::with_buf(1, width, std::mem::take(&mut pb.defs_buf));
            let fr = Frame {
                ir, tails, defs,
                from: std::mem::take(&mut pb.from), succ: std::mem::take(&mut pb.succ),
                pred_start: std::mem::take(&mut pb.pred_start), preds: std::mem::take(&mut pb.preds),
                header: std::mem::take(&mut pb.header), begin: std::mem::take(&mut pb.begin),
                end: std::mem::take(&mut pb.end), pads: vec![], skip: None, open: std::mem::take(&mut pb.open),
            };
            return (fr, pb);
        }
        pb.raw_from.clear();
        pb.raw_from.extend(0..n as u32);
        pb.raw_succ.clear();
        pb.raw_succ.extend(ir.blocks.iter().map(|b| targets(&b.term)));
        for t in &tails { pb.raw_succ[t.block as usize] = [0, NONE] }
        let mut entry = 0;
        // Nothing may jump to the entry block.
        if pb.raw_succ.iter().any(|s| s.contains(&0)) {
            entry = n as u32;
            pb.raw_from.push(NONE);
            pb.raw_succ.push([0, NONE]);
        }
        pb.back.clear();
        pb.back.resize(pb.raw_succ.len(), [false; 2]);
        search(&pb.raw_succ, entry, &mut pb.back, &mut pb.state, &mut pb.rpo, &mut pb.stack);
        if self.rotate {
            let count = pb.raw_succ.len();
            let copy = &mut pb.place;
            copy.clear();
            for b in 0..count {
                for side in 0..2 {
                    if !pb.back[b][side] { continue }
                    let h = pb.raw_succ[b][side];
                    if copy.is_empty() { copy.resize(count, NONE) }
                    if copy[h as usize] == NONE && rotatable(ir, h, &tails) {
                        copy[h as usize] = pb.raw_from.len() as u32;
                        pb.raw_from.push(h);
                    }
                }
            }
            if pb.raw_from.len() > count {
                for b in 0..count {
                    for side in 0..2 {
                        if pb.back[b][side] && copy[pb.raw_succ[b][side] as usize] != NONE { pb.raw_succ[b][side] = copy[pb.raw_succ[b][side] as usize] }
                    }
                }
                for c in count..pb.raw_from.len() { let s = pb.raw_succ[pb.raw_from[c] as usize]; pb.raw_succ.push(s) }
                pb.back.clear();
                pb.back.resize(pb.raw_succ.len(), [false; 2]);
                search(&pb.raw_succ, entry, &mut pb.back, &mut pb.state, &mut pb.rpo, &mut pb.stack);
            }
        }
        let m = pb.rpo.len();
        pb.place.clear();
        pb.place.resize(pb.raw_succ.len(), NONE);
        for (i, &b) in pb.rpo.iter().enumerate() { pb.place[b as usize] = i as u32 }
        pb.from.clear();
        pb.from.extend(pb.rpo.iter().map(|&b| pb.raw_from[b as usize]));
        pb.succ.clear();
        pb.succ.extend(pb.rpo.iter().map(|&b| pb.raw_succ[b as usize].map(|t| if t == NONE { NONE } else { pb.place[t as usize] })));
        pb.pred_start.clear();
        pb.pred_start.resize(m + 2, 0);
        for s in pb.succ.iter().flatten().filter(|&&s| s != NONE) { pb.pred_start[*s as usize + 2] += 1 }
        for i in 2..m + 2 { pb.pred_start[i] += pb.pred_start[i - 1] }
        pb.preds.clear();
        pb.preds.resize(pb.pred_start[m + 1] as usize, (0, 0));
        pb.header.clear();
        pb.header.resize(m, false);
        for (b, s) in pb.succ.iter().enumerate() {
            for side in 0..2 {
                if s[side] == NONE { continue }
                let to = s[side] as usize;
                pb.preds[pb.pred_start[to + 1] as usize] = (b as u32, side as u32);
                pb.pred_start[to + 1] += 1;
                pb.header[to] |= to <= b;
            }
        }
        let skip = (m > LONG).then(|| Skip::new(ir, &tails, &pb.from, &pb.succ, width));
        pb.begin.clear();
        pb.begin.push(cur);
        for _ in 1..m { pb.begin.push(self.block()); }
        pb.end.clear();
        pb.end.resize(m, NONE);
        let defs = Defs::with_buf(m, width, std::mem::take(&mut pb.defs_buf));
        let fr = Frame {
            ir, tails, defs,
            from: std::mem::take(&mut pb.from), succ: std::mem::take(&mut pb.succ),
            pred_start: std::mem::take(&mut pb.pred_start), preds: std::mem::take(&mut pb.preds),
            header: std::mem::take(&mut pb.header), begin: std::mem::take(&mut pb.begin),
            end: std::mem::take(&mut pb.end), pads: vec![], skip, open: std::mem::take(&mut pb.open),
        };
        (fr, pb)
    }

    /// Build `ir` with the given arguments, starting at the end of block `cur`.
    /// Returns the block in which control continues, and the result.
    /// `pad`: the block where a panic in it goes on, if its caller has something to clean up.
    fn frame(&mut self, ir: &'a IrFn, args: &[Value], cur: u32, depth: u32, inherited: Option<Loc>, pad: Option<u32>) -> (u32, Option<Value>) {
        let pb = PLAN_POOL.with(|p| p.borrow_mut().pop()).unwrap_or_default();
        let (mut fr, mut pb) = self.plan(ir, cur, pb);
        for (l, &a) in args.iter().enumerate() { fr.defs.set(0, l as u32, a) }
        let depth = depth + !fr.tails.is_empty() as u32;
        let rest = fr.tails.iter().find_map(|t| t.more).map(|m| m.0);
        let sum = ir.locals.len() as u32;
        if let Some(op) = rest {
            let v = self.node(Op::Const((op == BinOp::Mul) as u64), ir.ret);
            self.blocks[cur as usize].nodes.push(v);
            fr.defs.set(0, sum, v);
        }
        // Every turn of a loop around an inlined call has the same slots: what
        // is in them at the start of a call is undefined.
        let base = self.slots.len() as u32;
        self.raw_access |= ir.raw_access;
        self.slots.extend_from_slice(&ir.slots);
        let (after, cleans) = (after_panics(ir), self.inl.cleans);
        self.mixes |= ir.mixes;
        let mut vals = std::mem::take(&mut pb.vals);
        vals.clear();
        vals.resize(ir.insts.len(), NO);
        let mut returns: Vec<(u32, Option<Value>)> = vec![];
        'blocks: for b in 0..fr.from.len() as u32 {
            let mut cur = fr.begin[b as usize];
            let to = |fr: &Frame, side: usize| Edge { to: BlockId(fr.begin[fr.succ[b as usize][side] as usize]), args: vec![] };
            if fr.from[b as usize] == NONE {
                fr.end[b as usize] = cur;
                self.blocks[cur as usize].term = Term::Jump(to(&fr, 0));
                continue;
            }
            let bl = &ir.blocks[fr.from[b as usize] as usize];
            let loc = |pos| {
                let here = Loc { func: ir.sym, pos };
                if pos == pon_ir::Pos::CALLER { inherited.unwrap_or(here) } else { here }
            };
            // Does what can panic here have a Landing of its own?
            let lands = pon_ir::cleanup() && matches!(bl.term, pon_ir::Term::Branch { cond, .. } if matches!(ir.insts[cond.0 as usize], Inst::CallC { f: CFn::Landing, .. }));
            let tail = fr.tails.iter().find(|t| t.block == fr.from[b as usize]).map(|t| (t.call, t.more));
            for i in bl.start as usize..tail.map_or(bl.end, |t| t.0) as usize {
                let v = |v: &pon_ir::Value| vals[v.0 as usize];
                let (op, ty) = match &ir.insts[i] {
                    Inst::Const { ty, bits } => (Op::Const(*bits), *ty),
                    Inst::Checked => (Op::Const(self.checks as u64), Ty::Bool),
                    Inst::Get(l) => { vals[i] = self.read(&mut fr, b, l.0, 0); continue }
                    Inst::Set(l, a) => {
                        fr.defs.set(b, l.0, v(a));
                        continue;
                    }
                    Inst::Bin { op, ty, a, b, trap, pos } => {
                        let trap = match op {
                            BinOp::Div | BinOp::Rem => !ty.is_float(),
                            BinOp::And | BinOp::Or | BinOp::Xor => false,
                            _ => *trap && self.checks,
                        };
                        (Op::Bin { op: *op, a: v(a), b: v(b), trap, loc: loc(*pos) }, *ty)
                    }
                    Inst::Cmp { op, a, b, .. } => (Op::Cmp { op: *op, a: v(a), b: v(b) }, Ty::Bool),
                    Inst::Not { ty, a } => (Op::Not(v(a)), *ty),
                    Inst::Neg { ty, a, trap, pos } => (Op::Neg { a: v(a), trap: *trap && self.checks, loc: loc(*pos) }, *ty),
                    Inst::Cast { to, a, .. } => (Op::Cast(v(a)), *to),
                    Inst::PrintStr(s) => (Op::PrintStr(self.string(ir, *s)), Ty::Unit),
                    Inst::PrintVal { a, .. } => (Op::PrintVal(v(a)), Ty::Unit),
                    Inst::Call { args, ret, .. } | Inst::CallAt { args, ret } => {
                        let op = |a: &pon_ir::Value| self.nodes[vals[a.0 as usize].0 as usize].op;
                        let (callee, args) = match (&ir.insts[i], args.split_last()) {
                            (Inst::Call { callee, .. }, _) => (Some(*callee), &args[..]),
                            // Which function it is may be known here.
                            (_, Some((at, rest))) if let Op::FnAddr(callee) = op(at) => (Some(callee), rest),
                            _ => (None, &args[..]),
                        };
                        let Some(callee) = callee else {
                            let start = self.pool.len() as u32;
                            self.pool.extend(args.iter().map(v));
                            vals[i] = self.node(Op::CallAt { args: Args { start, len: args.len() as u32 } }, *ret);
                            if lands || pad.is_some() { cur = self.alone(cur) }
                            self.blocks[cur as usize].nodes.push(vals[i]);
                            if let Some(pad) = pad && !lands { cur = self.land(cur, pad) }
                            continue
                        };
                        let caller = match ir.insts[i] {
                            Inst::Call { caller, .. } => loc(caller),
                            _ => loc(pon_ir::Pos::default()),
                        };
                        let consts = args.iter().filter(|a| matches!(op(a), Op::Const(_))).count();
                        // Not every address of a slot looks like one, but most do.
                        let slot = args.iter().any(|a| match op(a) { Op::SlotAddr(_) => true, Op::Bin { op: BinOp::Add, a, .. } => matches!(self.nodes[a.0 as usize].op, Op::SlotAddr(_)), _ => false });
                        // In a callee, only its first block runs whenever it is called.
                        let sometimes = self.inl.sometimes;
                        self.inl.sometimes |= self.inl.stack.len() > 1 && fr.from[b as usize] != 0;
                        self.inl.cleans = cleans || after.get(i).is_some_and(|a| *a);
                        if let Some(inner) = self.inl.choose(callee, consts as u32, slot, depth + bl.loop_depth) {
                            let args: Vec<Value> = args.iter().map(v).collect();
                            self.changed_cfg = true;
                            self.inl.stack.push(callee);
                            let own = if lands { let x = self.block(); fr.pads.push((b, x)); Some(x) } else { pad };
                            let (next, r) = self.frame(inner, &args, cur, depth + bl.loop_depth, (caller.pos != pon_ir::Pos::default()).then_some(caller), own);
                            self.inl.stack.pop();
                            self.inl.sometimes = sometimes;
                            self.inl.cleans = cleans;
                            cur = next;
                            vals[i] = r.unwrap_or(NO);
                            continue;
                        }
                        self.inl.sometimes = sometimes;
                        self.inl.cleans = cleans;
                        // Constants and other numbers lead nowhere.
                        if args.iter().any(|a| { let n = self.nodes[vals[a.0 as usize].0 as usize]; n.ty == Ty::Usize && !matches!(n.op, Op::Const(_)) }) { self.inl.lend(callee); }
                        let start = self.pool.len() as u32;
                        self.pool.extend(args.iter().map(v));
                        (Op::Call { callee, caller, args: Args { start, len: args.len() as u32 } }, *ret)
                    }
                    Inst::FnAddr(sym) => (Op::FnAddr(*sym), Ty::Usize),
                    Inst::Atomic { op, ty, args } => {
                        let start = self.pool.len() as u32;
                        self.pool.extend(args.iter().map(v));
                        (Op::Atomic { op: *op, ty: *ty, args: Args { start, len: args.len() as u32 } }, op.ret(*ty))
                    }
                    // Its instruction was a call whose body is here now, where every panic has a Landing.
                    Inst::CallC { f: CFn::Landing, .. } if fr.pads.last().is_some_and(|p| p.0 == b) => continue,
                    // The caller goes on cleaning up.
                    Inst::CallC { f: CFn::Resume, .. } if let Some(pad) = pad => {
                        fr.end[b as usize] = cur;
                        self.blocks[cur as usize].term = Term::Jump(Edge { to: BlockId(pad), args: vec![] });
                        continue 'blocks;
                    }
                    Inst::CallC { f, args } => {
                        let start = self.pool.len() as u32;
                        self.pool.extend(args.iter().map(v));
                        (Op::CallC { f: *f, args: Args { start, len: args.len() as u32 } }, f.sig().1)
                    }
                    Inst::Float { op, ty, a } => (Op::Float { op: *op, a: v(a) }, *ty),
                    Inst::Fma { ty, a, b, c } => (Op::Fma { a: v(a), b: v(b), c: v(c) }, *ty),
                    Inst::Bit { op, ty, a } => (Op::Bit { op: *op, a: v(a) }, match op {
                        BitOp::LeadingZeros | BitOp::TrailingZeros | BitOp::CountOnes => Ty::U32,
                        BitOp::SwapBytes | BitOp::ReverseBits => *ty,
                    }),
                    Inst::Rotate { left, ty, a, b } => (Op::Rotate { left: *left, a: v(a), b: v(b) }, *ty),
                    Inst::MulHi { ty, a, b } => (Op::MulHi { a: v(a), b: v(b) }, *ty),
                    Inst::SlotAddr(s) => (Op::SlotAddr(SlotId(base + s.0)), Ty::Usize),
                    Inst::StrAddr(s) => (Op::StrAddr(self.string(ir, *s)), Ty::Usize),
                    Inst::TableAddr(n) => {
                        let t = &ir.tables[*n as usize];
                        let i = self.tables.iter().position(|o| Arc::ptr_eq(o, t)).unwrap_or(self.tables.len());
                        if i == self.tables.len() { self.tables.push(t.clone()) }
                        (Op::TableAddr(i as u32), Ty::Usize)
                    }
                    Inst::Load { ty, addr, off } => (Op::Load { addr: v(addr), off: *off }, *ty),
                    Inst::Store { ty, addr, off, a } => {
                        let mut a = v(a);
                        // The node takes its type from the value, and it matters which it is.
                        if self.nodes[a.0 as usize].ty != *ty { a = self.node(Op::Cast(a), *ty); self.blocks[cur as usize].nodes.push(a) }
                        (Op::Store { addr: v(addr), off: *off, a }, Ty::Unit)
                    }
                    Inst::Copy { to, from, size, align } => (Op::Copy { to: v(to), from: v(from), size: *size, align: *align }, Ty::Unit),
                    Inst::Bounds { index, len, pos } => (Op::Bounds { index: v(index), len: v(len), loc: loc(*pos) }, Ty::Unit),
                    Inst::PrintFixed { a, digits } => (Op::PrintFixed { a: v(a), digits: *digits }, Ty::Unit),
                    Inst::PrintBytes { addr, len } => (Op::PrintBytes { addr: v(addr), len: v(len) }, Ty::Unit),
                    Inst::Format { a, debug, buf, .. } => (Op::Format { a: v(a), debug: *debug, buf: v(buf) }, Ty::Usize),
                    Inst::FormatFixed { a, digits, buf } => (Op::FormatFixed { a: v(a), digits: *digits, buf: v(buf) }, Ty::Usize),
                    Inst::PanicBytes { addr, len, pos } => (Op::PanicBytes { addr: v(addr), len: v(len), loc: loc(*pos) }, Ty::Unit),
                };
                vals[i] = self.node(op, ty);
                let led = (lands || pad.is_some()) && self.panics(vals[i]);
                if led { cur = self.alone(cur) }
                self.blocks[cur as usize].nodes.push(vals[i]);
                if let Some(pad) = pad && !lands && led { cur = self.land(cur, pad) }
                // Nothing runs after these, except what cleans up.
                if (matches!(op, Op::PanicBytes { .. } | Op::CallC { f: CFn::Exit, .. }) || matches!(op, Op::Call { callee, .. } if self.inl.no_return(callee))) && fr.pads.last().is_none_or(|p| p.0 != b) {
                    if lands {
                        let own = self.block();
                        fr.pads.push((b, own));
                        self.blocks[own as usize].term = Term::Jump(to(&fr, 0));
                        if led { cur = self.land(cur, own) }
                    }
                    fr.end[b as usize] = cur;
                    self.changed_cfg = true;
                    self.blocks[cur as usize].term = Term::Unreachable;
                    continue 'blocks;
                }
            }
            let add = |w: &mut Self, fr: &mut Frame, op, v| {
                let a = w.read(fr, b, sum, 0);
                let v = w.node(crate::walk::plain(op, a, v), ir.ret);
                w.blocks[cur as usize].nodes.push(v);
                v
            };
            fr.end[b as usize] = cur;
            if let Some((call, more)) = tail {
                if let Some((op, v)) = more { let v = add(self, &mut fr, op, vals[v.0 as usize]); fr.defs.set(b, sum, v) }
                if let Inst::Call { args, .. } = &ir.insts[call as usize] {
                    for (l, a) in args.iter().enumerate() { fr.defs.set(b, l as u32, vals[a.0 as usize]) }
                }
                self.blocks[cur as usize].term = Term::Jump(to(&fr, 0));
                continue;
            }
            if let Some(&(of, pad)) = fr.pads.last() && of == b {
                self.blocks[pad as usize].term = Term::Jump(to(&fr, 0));
                self.blocks[cur as usize].term = Term::Jump(to(&fr, 1));
                continue;
            }
            if let (pon_ir::Term::Panic { msg, pos }, Some(pad)) = (&bl.term, pad) {
                let s = self.string(ir, *msg);
                let (addr, len) = (self.node(Op::StrAddr(s), Ty::Usize), self.node(Op::Const(ir.strs[*msg as usize].len() as u64 | if pon_ir::cleanup() { pon_ir::LASTS } else { 0 }), Ty::Usize));
                let v = self.node(Op::PanicBytes { addr, len, loc: loc(*pos) }, Ty::Unit);
                cur = self.alone(cur);
                self.blocks[cur as usize].nodes.extend([addr, len, v]);
                self.land(cur, pad);
                continue;
            }
            self.blocks[cur as usize].term = match &bl.term {
                pon_ir::Term::Jump(_) => Term::Jump(to(&fr, 0)),
                pon_ir::Term::Branch { cond, .. } => Term::Branch { cond: vals[cond.0 as usize], then: to(&fr, 0), els: to(&fr, 1) },
                pon_ir::Term::Return(v) => {
                    let mut v = v.map(|v| vals[v.0 as usize]);
                    if let (Some(op), Some(x)) = (rest, v) { v = Some(add(self, &mut fr, op, x)) }
                    if self.inl.stack.len() > 1 { returns.push((cur, v)) }
                    Term::Return(v)
                }
                pon_ir::Term::Panic { msg, pos } => Term::Panic { msg: self.string(ir, *msg), loc: loc(*pos) },
                pon_ir::Term::Unreachable => Term::Unreachable,
            };
        }
        // Reading a local for one parameter may open others.
        while let Some((b, l, v)) = fr.open.pop() {
            let list = &mut pb.args;
            list.clear();
            for p in fr.preds_of(b) {
                let (p, side) = fr.preds[p];
                let a = self.read(&mut fr, p, l, 0);
                list.push((fr.edge(p, side), a));
            }
            self.joins.add(v, fr.begin[b as usize], list);
        }
        if fr.open.capacity() <= PLAN_CAP { pb.open = fr.open; }
        pb.from = fr.from;
        pb.succ = fr.succ;
        pb.pred_start = fr.pred_start;
        pb.preds = fr.preds;
        pb.header = fr.header;
        pb.begin = fr.begin;
        pb.end = fr.end;
        let defs_buf = fr.defs.into_buf();
        if defs_buf.capacity() <= PLAN_CAP { pb.defs_buf = defs_buf; }
        if vals.capacity() <= PLAN_CAP { pb.vals = vals; }
        if pb.raw_from.capacity() <= PLAN_CAP && pb.from.capacity() <= PLAN_CAP {
            PLAN_POOL.with(|p| { let mut p = p.borrow_mut(); if p.len() < 4 { p.push(pb); } });
        }
        if self.inl.stack.len() == 1 { return (cur, None) }
        if let [(end, v)] = returns[..] { return (end, v) }
        let next = self.block();
        for &(b, _) in &returns { self.blocks[b as usize].term = Term::Jump(Edge { to: BlockId(next), args: vec![] }) }
        if ir.ret == Ty::Unit { return (next, None) }
        if returns.is_empty() {
            // `next` is unreachable.
            let v = self.node(Op::Const(0), ir.ret);
            self.blocks[next as usize].nodes.push(v);
            return (next, Some(v));
        }
        let v = self.node(Op::Param, ir.ret);
        let list: Vec<(u32, Value)> = returns.iter().map(|&(b, v)| (b * 2, v.unwrap_or(NO))).collect();
        self.joins.add(v, next, &list);
        (next, Some(v))
    }

    /// Value of a local at the end of a block as far as it has been built.
    fn read(&mut self, fr: &mut Frame, first: u32, l: u32, nest: u32) -> Value {
        let mut b = first;
        // Blocks passed on a long way are told the answer too.
        let (mut steps, mut path) = (0, vec![]);
        let v = loop {
            let v = fr.defs.get(b, l);
            if v != NO { break v }
            steps += 1;
            if steps > 4 { path.push(b) }
            if let Some(d) = fr.skip.as_ref().and_then(|s| s.over(b, l)) { b = d; continue }
            let ps = fr.preds_of(b);
            let ty = fr.ty(l);
            if ps.is_empty() {
                let v = self.node(Op::Const(0), ty);
                self.undefined.push(v);
                break v;
            }
            if fr.header[b as usize] || nest > MAX_NEST && ps.len() > 1 {
                let v = self.node(Op::Param, ty);
                fr.defs.set(b, l, v);
                fr.open.push((b, l, v));
                break v;
            }
            if ps.len() == 1 { b = fr.preds[ps.start].0; continue }
            // The usual two incoming edges fit on the stack.
            let mut pair = [(0, NO); 2];
            let mut many;
            let list = if ps.len() == 2 { &mut pair[..] } else {
                many = vec![(0, NO); ps.len()];
                &mut many[..]
            };
            for (item, p) in list.iter_mut().zip(ps) {
                let (p, side) = fr.preds[p];
                let a = self.read(fr, p, l, nest + 1);
                *item = (fr.edge(p, side), a);
            }
            let v = if list.iter().all(|a| a.1 == list[0].1) { list[0].1 } else {
                let v = self.node(Op::Param, ty);
                self.joins.add(v, fr.begin[b as usize], list);
                v
            };
            fr.defs.set(b, l, v);
            break v;
        };
        if b != first { fr.defs.set(first, l, v) }
        for b in path { fr.defs.set(b, l, v) }
        v
    }

    fn finish(mut self, f: &IrFn) -> (Func, Vec<SymId>, Vec<(SymId, crate::Size)>, Vec<Lent>) {
        let mut rep = vec![];
        let any = if self.joins.is_empty() {
            false
        } else {
            rep = identity(self.nodes.len());
            let any = self.joins.copies(&mut rep);
            self.joins.connect(&rep, &mut self.blocks);
            any
        };
        if !self.undefined.is_empty() {
            self.blocks[0].nodes.splice(0..0, self.undefined);
        }
        let mut out = Func { raw_access: self.raw_access, sym: f.sym, ret: f.ret, nodes: self.nodes, pool: self.pool, blocks: self.blocks, slots: self.slots, promises: f.promises.clone(), mixes: self.mixes, strs: self.strs, tables: self.tables };
        self.joins.recycle();
        if any { rewrite(&mut out, &rep) }
        if !rep.is_empty() { crate::cfg::recycle(rep) }
        if self.changed_cfg { crate::cfg::reorder(&mut out); }
        (out, self.inl.consulted, self.inl.sizes, self.inl.lent)
    }
}
