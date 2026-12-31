//! Ways through a block that already know where its branch goes.
//!
//! `while let Some(x) = v.pop()` makes a number for the variant in two branches, and then looks
//! at that number. The way from each of the two gets its own copy of the block that looks, which
//! needs no branch. In a loop, `while let Some(x) = at { .. at = next(x) }`, it goes straight to the next
//! turn or out of the loop. As that block no longer stands before what follows, values made in it can
//! come from several places afterwards, which `repair` sorts out.
//!
//! A way may also know the number from a branch that it has behind it: after `match (state, c)` the arms for the rest
//! look at the state once more, and the way out of a failed test of `c` comes from where the state is known.
use crate::cfg::*;
use pon_ir::{CmpOp, Ty};
use crate::clean::join;
use crate::peel::repair;
use crate::walk::{Range, decide, invert};
use pon_ssa::{Block, BlockId, Func, Op, Term, Value, interp};

/// Nodes in a block that is copied, and nodes and blocks that all copies in one round may have.
const MAX_NODES: usize = 12;
const MAX_ALL: usize = 256;
/// Blocks that a way looks back at.
const MAX_BACK: usize = 8;
/// Nodes in the end of a loop that is copied, and how often it may be.
const MAX_TAIL: usize = 4;
const MAX_ARMS: usize = 16;

/// The value of `v`, for one that comes into block `b` with these arguments, if it is known.
fn known(f: &Func, b: &Block, args: &[Value], v: Value) -> Option<u64> {
    let of = |v: Value| known(f, b, args, v);
    // Something that is marked as an address or a length.
    let place = |v: Value| {
        let v = b.params.iter().position(|p| *p == v).map_or(v, |i| args[i]);
        crate::walk::marked(f, f.node(v).op, f.ty(v)).is_some()
    };
    match f.node(v).op {
        Op::Const(c) => Some(c),
        Op::Param => {
            let i = b.params.iter().position(|p| *p == v)?;
            if let Op::Const(c) = f.node(args[i]).op { Some(c) } else { None }
        }
        _ if !b.nodes.contains(&v) => None,
        Op::Cmp { op: op @ (CmpOp::Eq | CmpOp::Ne), a, b } if place(a) && of(b).is_some_and(|c| c > i64::MAX as u64) => Some((op == CmpOp::Ne) as u64),
        Op::Cmp { op, a, b } => Some(interp::cmp(op, f.ty(a), of(a)?, of(b)?) as u64),
        Op::Not(a) => Some(interp::mask(f.ty(v), !of(a)?)),
        Op::Cast(a) => Some(interp::cast(f.ty(a), f.ty(v), of(a)?)),
        Op::Bits(a) => of(a),
        _ => None,
    }
}

/// A number compared with a constant.
fn test(f: &Func, c: Value) -> Option<(CmpOp, Value, i128)> {
    match f.node(c).op {
        Op::Cmp { op, a, b } if !f.ty(a).is_float() && let Op::Const(k) = f.node(b).op => Some((op, a, interp::wide(f.ty(a), k))),
        _ => None,
    }
}

/// The same as `known` for such a test, from the branches that lie behind edge `e`, up to where ways meet.
fn behind(f: &Func, preds: &Preds, b: &Block, mut e: u32, cond: Value) -> Option<u64> {
    let (op, mut v, k) = test(f, cond)?;
    if let Some(i) = b.params.iter().position(|p| *p == v) { v = edge(f, e).args[i] }
    let mut range = Range::of(f.ty(v));
    for _ in 0..MAX_BACK {
        let p = e as usize / 2;
        if let Term::Branch { cond, .. } = f.blocks[p].term && let Some((now, a, c)) = test(f, cond) && a == v {
            let now = if e % 2 == 0 { now } else { invert(now) };
            // A hole in the range.
            if now == CmpOp::Ne && c == k && matches!(op, CmpOp::Eq | CmpOp::Ne) { return Some((op == CmpOp::Ne) as u64) }
            range = range.that(now, c);
        }
        let [up] = *preds.of(p) else { break };
        if let Some(i) = f.blocks[p].params.iter().position(|p| *p == v) { v = edge(f, up).args[i] }
        e = up;
    }
    // Nothing at all: nobody comes this way.
    if range.lo > range.hi { return None }
    decide(op, range, Range::one(k)).map(|yes| yes as u64)
}

/// Lead an edge into a block through a copy of that block, which ends as `term` says.
fn detour(f: &mut Func, e: u32, twins: &mut Vec<(Value, Value)>, term: impl Fn(&Term) -> Term) {
    let t = edge(f, e).to.0 as usize;
    let Block { params, nodes, term: old, loop_depth } = f.blocks[t].clone();
    let first = twins.len();
    let mut copy = |f: &mut Func, list: Vec<Value>| list.into_iter().map(|v| {
        f.nodes.push(f.nodes[v.0 as usize]);
        let new = Value(f.nodes.len() as u32 - 1);
        twins.push((v, new));
        new
    }).collect::<Vec<_>>();
    let (params, nodes) = (copy(f, params), copy(f, nodes));
    let mine = &twins[first..];
    let map = |v: Value| mine.iter().find(|t| t.0 == v).map_or(v, |t| t.1);
    for v in &nodes {
        let op = &mut f.nodes[v.0 as usize].op;
        own_args(op, &mut f.pool);
        map_operands(op, &mut f.pool, map);
    }
    let mut term = term(&old);
    map_term(&mut term, map);
    f.blocks.push(Block { params, nodes, term, loop_depth });
    let new = BlockId(f.blocks.len() as u32 - 1);
    if let Some(e) = edges_mut(&mut f.blocks[e as usize / 2].term).nth(e as usize % 2) { e.to = new }
}

/// A lexicographic comparison collects signs from several comparisons and
/// tests the result. Pass the answer that each predecessor already has.
fn signs(f: &mut Func, t: usize, incoming: &[u32], cond: Value) -> bool {
    let Op::Cmp { op, a, b } = f.node(cond).op else { return false };
    if !f.ty(a).is_signed() || incoming.is_empty() { return false }
    // Reverse and derived comparisons can test equality again after all
    // equal fields have already gone down a different edge.
    if op == CmpOp::Eq && f.node(b).op == Op::Const(0) {
        let Some(i) = f.blocks[t].params.iter().position(|&p| p == a) else { return false };
        for &e in incoming {
            let Some((x, y, _)) = crate::walk::ordering(f, edge(f, e).args[i]) else { return false };
            let Term::Branch { cond, .. } = f.blocks[e as usize / 2].term else { return false };
            let Op::Cmp { op, a, b } = f.node(cond).op else { return false };
            if op != (if e % 2 == 0 { CmpOp::Ne } else { CmpOp::Eq }) || !((a, b) == (x, y) || (a, b) == (y, x)) { return false }
        }
        // Leave the edges intact until cleanup. This round still uses the predecessor list.
        f.nodes[cond.0 as usize].op = Op::Const(0);
        return true
    }
    if op != CmpOp::Lt || f.node(b).op != Op::Const(1) { return false }
    let Some(i) = f.blocks[t].params.iter().position(|&p| p == a) else { return false };
    let greater = |f: &Func, e| crate::walk::ordering(f, edge(f, e).args[i]).map(|o| o.2);
    if !incoming.iter().all(|&e| greater(f, e).is_some()) { return false }
    let p = Value(f.nodes.len() as u32);
    f.nodes.push(pon_ssa::Node { op: Op::Param, ty: Ty::Bool });
    f.blocks[t].params.push(p);
    for &e in incoming {
        let gt = greater(f, e).unwrap();
        edges_mut(&mut f.blocks[e as usize / 2].term).nth(e as usize % 2).unwrap().args.push(gt);
    }
    f.nodes[cond.0 as usize].op = Op::Not(p);
    true
}

/// Blocks of a loop that `turns` looks at.
const MAX_LOOP: usize = 1000;

/// May the ways into the first block `t` of a loop go around it? With `while let Some(x) = at { .. at = next(x) }`, each way back
/// knows whether there is another turn. A way around it would be a second way into the loop, unless every way back takes one,
/// and only one side stays in the loop: then the loop begins at that side.
fn turns(f: &Func, preds: &Preds, t: usize, cond: Value, most: usize) -> bool {
    let all = preds.of(t);
    if all.len() > most || !all.iter().all(|&e| (e as usize / 2) < t || e as usize / 2 > t && known(f, &f.blocks[t], &edge(f, e).args, cond).is_some()) { return false }
    let mut body = vec![t as u32];
    let mut inside = vec![false; f.blocks.len()];
    inside[t] = true;
    let mut take = |body: &mut Vec<u32>, b: u32| if !std::mem::replace(&mut inside[b as usize], true) { body.push(b) };
    for e in all { if *e as usize / 2 > t { take(&mut body, e / 2) } }
    let mut i = 1;
    while i < body.len() {
        // Another way into it, or too many.
        if body[i] == 0 || body.len() > MAX_LOOP { return false }
        for e in preds.of(body[i] as usize) { take(&mut body, e / 2) }
        i += 1;
    }
    f.blocks[t].term.edges().filter(|e| inside[e.to.0 as usize]).count() == 1
}

/// One round. `far`: look at the branches behind each way too, for tests in loops. Returns whether there was anything to do.
pub fn thread(f: &mut Func, far: bool) -> bool {
    let n = f.blocks.len();
    let mut preds = None;
    let mut left = MAX_ALL;
    let mut changed = false;
    // Values and their copies.
    let mut twins: Vec<(Value, Value)> = vec![];
    let mut back = false;
    // For each block, up to where the loops that begin before it go.
    let mut ends = vec![];
    if far {
        ends.resize(n, 0);
        for b in 0..n { for e in f.blocks[b].term.edges() { let to = e.to.0 as usize; if to <= b { ends[to] = b } } }
        if ends.iter().all(|e| *e == 0) { return false }
        for b in 1..n { ends[b] = ends[b].max(ends[b - 1]) }
    }
    for t in 1..n {
        let bl = &f.blocks[t];
        let Term::Branch { cond, .. } = bl.term else { continue };
        if bl.nodes.len() > MAX_NODES { continue }
        let far = far && ends[t] >= t && test(f, cond).is_some_and(|c| !bl.nodes.contains(&c.1));
        let here = bl.params.contains(&cond) || bl.nodes.contains(&cond);
        if !far && (bl.params.is_empty() || !here) { continue }
        let size = bl.nodes.len() + 1;
        let preds = preds.get_or_insert_with(|| Preds::new(f));
        if bl.params.is_empty() && preds.of(t).len() < 2 { continue }
        if preds.of(t).iter().any(|e| *e as usize / 2 >= t) {
            // Once a block is copied, the old predecessor list can miss an edge.
            if f.blocks.len() > n || !turns(f, preds, t, cond, left / size) { continue }
            back = true;
        }
        if here && f.blocks.len() == n && signs(f, t, preds.of(t), cond) { changed = true; continue }
        for &e in preds.of(t) {
            let bl = &f.blocks[t];
            let Some(c) = known(f, bl, &edge(f, e).args, cond).or_else(|| if far { behind(f, preds, bl, e, cond) } else { None }) else { continue };
            if left < size { break }
            left -= size;
            detour(f, e, &mut twins, |old| match old {
                Term::Branch { then, els, .. } => Term::Jump(if c != 0 { then } else { els }.clone()),
                _ => unreachable!("it ends with a branch"),
            });
        }
    }
    settle(f, n, &twins, back) || changed
}

/// Give the arms of a `match` in a loop their own copies of a short end of the loop, so that
/// each goes straight back: jumps that are taken are what such loops wait for.
pub fn tails(f: &mut Func) -> bool {
    let n = f.blocks.len();
    let mut twins = vec![];
    let mut preds = None;
    for t in 1..n {
        let bl = &f.blocks[t];
        if bl.nodes.len() > MAX_TAIL || !matches!(bl.term, Term::Branch { .. }) || !bl.term.edges().any(|e| e.to.0 as usize <= t) { continue }
        let preds = preds.get_or_insert_with(|| Preds::new(f));
        if preds.of(t).iter().any(|e| *e as usize / 2 >= t) { continue }
        let jumps: Vec<u32> = preds.of(t).iter().copied().filter(|e| matches!(f.blocks[*e as usize / 2].term, Term::Jump(_))).collect();
        if preds.of(t).len() < 2 || jumps.len() > MAX_ARMS { continue }
        for e in jumps { detour(f, e, &mut twins, Term::clone) }
    }
    settle(f, n, &twins, false) && { join(f); true }
}

/// Nodes on a way back that is copied by `states`.
const MAX_WAY: usize = 16;

/// A block on a way, the side on which the way leaves it, and whether it is known to do so.
#[derive(Clone, Copy)]
struct Step { block: usize, side: usize, sure: bool }

/// A way from the end of a loop through its first block and the tests after it.
struct Way<'a> {
    f: &'a Func,
    blocks: Vec<Step>,
    /// What the parameters of the blocks are, as far as it is known.
    params: Vec<(Value, Option<u64>)>,
    size: usize,
}
impl Way<'_> {
    /// `v` as the blocks on the way see it.
    fn known(&self, v: Value) -> Option<u64> {
        if let Some(p) = self.params.iter().find(|p| p.0 == v) { return p.1 }
        match self.f.node(v).op {
            Op::Const(c) => Some(c),
            _ if !self.blocks.iter().any(|b| self.f.blocks[b.block].nodes.contains(&v)) => None,
            Op::Cmp { op, a, b } => Some(interp::cmp(op, self.f.ty(a), self.known(a)?, self.known(b)?) as u64),
            Op::Not(a) => Some(interp::mask(self.f.ty(v), !self.known(a)?)),
            Op::Cast(a) => Some(interp::cast(self.f.ty(a), self.f.ty(v), self.known(a)?)),
            Op::Bits(a) => self.known(a),
            _ => None,
        }
    }
    /// Go into block `t` with these arguments. Returns whether there was room for it.
    fn enter(&mut self, t: usize, args: Vec<Option<u64>>) -> bool {
        let bl = &self.f.blocks[t];
        self.size += bl.nodes.len() + 1;
        self.params.extend(bl.params.iter().copied().zip(args));
        self.blocks.push(Step { block: t, side: 0, sure: false });
        self.size <= MAX_WAY
    }
    /// Leave the last block on this side. Returns the next block and its arguments.
    fn leave(&mut self, side: usize, sure: bool) -> (usize, Vec<Option<u64>>) {
        let last = self.blocks.len() - 1;
        self.blocks[last] = Step { side, sure, ..self.blocks[last] };
        let e = edge(self.f, (self.blocks[last].block * 2 + side) as u32);
        (e.to.0 as usize, e.args.iter().map(|v| self.known(*v)).collect())
    }
}

/// A `match` on a state in a loop: an arm that leads to the same state again goes straight to where
/// this state is worked on, through copies of the end of the loop, its first block and the tests of
/// the state. It must be the arm of just this state: then the place where it goes dominates it, and
/// becomes the first block of an inner loop.
pub fn states(f: &mut Func) -> bool {
    let n = f.blocks.len();
    if !(1..n).any(|b| f.blocks[b].term.edges().any(|e| e.to.0 as usize <= b)) { return false }
    let preds = Preds::new(f);
    let mut dom = None;
    let first = |b: usize| preds.of(b).iter().any(|e| *e as usize / 2 >= b);
    let mut found: Vec<(u32, Vec<Step>)> = vec![];
    let mut left = MAX_ALL;
    for h in 1..n {
        let bl = &f.blocks[h];
        if bl.params.is_empty() || bl.nodes.len() > MAX_NODES || !matches!(bl.term, Term::Branch { .. }) || !first(h) { continue }
        let dom = dom.get_or_insert_with(|| Dom::new(n, &preds));
        // The way of edge `e`, which goes to `h` or, by way of the end `m` of the loop, to `h`.
        let way = |e: u32, m: Option<(usize, usize)>| -> Option<(Vec<Step>, usize)> {
            let from = e as usize / 2;
            let mut w = Way { f, blocks: vec![], params: vec![], size: 0 };
            let mut args = edge(f, e).args.iter().map(|v| if let Op::Const(c) = f.node(*v).op { Some(c) } else { None }).collect();
            if let Some((m, side)) = m {
                if !w.enter(m, args) { return None }
                (_, args) = w.leave(side, false);
            }
            let mut best = None;
            let mut at = h;
            let mut tests = 0;
            while (at == h || !first(at)) && !w.blocks.iter().any(|b| b.block == at) {
                if !w.enter(at, args) { break }
                let side = match &f.blocks[at].term {
                    Term::Branch { cond, .. } => match w.known(*cond) { Some(c) => { tests += 1; (c == 0) as usize } None => break },
                    Term::Jump(_) => 0,
                    _ => break,
                };
                (at, args) = w.leave(side, true);
                if tests > 0 && at != h && dom.dominates(at, from) { best = Some((w.blocks.len(), w.size)) }
            }
            best.map(|(k, size)| { w.blocks.truncate(k); (w.blocks, size) })
        };
        for &e in preds.of(h) {
            let p = e as usize / 2;
            if p < h { continue }
            // A second way into the loop is not looked at.
            if !dom.dominates(h, p) { break }
            let mut take = |e: u32, m| {
                if let Some((blocks, size)) = way(e, m) && size <= left && !found.iter().any(|w| w.0 == e) { left -= size; found.push((e, blocks)); true } else { false }
            };
            if take(e, None) || p == h { continue }
            let end = &f.blocks[p];
            if end.nodes.len() > MAX_TAIL || !matches!(end.term, Term::Jump(_) | Term::Branch { .. }) || first(p) { continue }
            for &e2 in preds.of(p) { take(e2, Some((p, e as usize % 2))); }
        }
    }
    let mut twins = vec![];
    let moved: Vec<u32> = found.iter().map(|w| w.0).collect();
    for (mut e, blocks) in found {
        // A block that has been led elsewhere is not the same any more.
        if blocks.iter().any(|s| moved.contains(&(s.block as u32 * 2)) || moved.contains(&(s.block as u32 * 2 + 1))) { continue }
        for s in blocks {
            debug_assert_eq!(edge(f, e).to.0 as usize, s.block);
            let new = f.blocks.len() as u32;
            detour(f, e, &mut twins, |old| match old {
                Term::Branch { then, els, .. } if s.sure => Term::Jump(if s.side == 0 { then } else { els }.clone()),
                old => old.clone(),
            });
            e = new * 2 + if s.sure { 0 } else { s.side as u32 };
        }
    }
    settle(f, n, &twins, true) && { join(f); true }
}

/// Put everything in order after there were `n` blocks.
fn settle(f: &mut Func, n: usize, twins: &[(Value, Value)], back: bool) -> bool {
    if f.blocks.len() == n { return false }
    reorder(f);
    if !twins.is_empty() { repair(f, twins, back) }
    true
}
