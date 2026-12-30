//! Ways through a block that already know where its branch goes.
//!
//! `while let Some(x) = v.pop()` makes a number for the variant in two branches, and then looks
//! at that number. The way from each of the two gets its own copy of the block that looks, which
//! needs no branch. As that block no longer stands before what follows, values made in it can
//! come from several places afterwards, which `repair` sorts out.
use crate::cfg::*;
use pon_ir::{CmpOp, Ty};
use crate::clean::join;
use crate::peel::repair;
use pon_ssa::{Block, BlockId, Func, Op, Term, Value, interp};

/// Nodes in a block that is copied, and nodes and blocks that all copies in one round may have.
const MAX_NODES: usize = 12;
const MAX_ALL: usize = 256;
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
        _ => None,
    }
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

/// One round. Returns whether there was anything to do.
pub fn thread(f: &mut Func) -> bool {
    let n = f.blocks.len();
    let mut preds = None;
    let mut left = MAX_ALL;
    let mut changed = false;
    // Values and their copies.
    let mut twins: Vec<(Value, Value)> = vec![];
    for t in 1..n {
        let bl = &f.blocks[t];
        let Term::Branch { cond, .. } = bl.term else { continue };
        if bl.nodes.len() > MAX_NODES || bl.params.is_empty() || !bl.params.contains(&cond) && !bl.nodes.contains(&cond) { continue }
        let size = bl.nodes.len() + 1;
        let preds = preds.get_or_insert_with(|| Preds::new(f));
        // A way around the first block of a loop would be a second way into it.
        if preds.of(t).iter().any(|e| *e as usize / 2 >= t) { continue }
        // Once a block is copied, the old predecessor list can miss an edge.
        if f.blocks.len() == n && signs(f, t, preds.of(t), cond) { changed = true; continue }
        for &e in preds.of(t) {
            let Some(c) = known(f, &f.blocks[t], &edge(f, e).args, cond) else { continue };
            if left < size { break }
            left -= size;
            detour(f, e, &mut twins, |old| match old {
                Term::Branch { then, els, .. } => Term::Jump(if c != 0 { then } else { els }.clone()),
                _ => unreachable!("it ends with a branch"),
            });
        }
    }
    settle(f, n, &twins) || changed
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
    settle(f, n, &twins) && { join(f); true }
}

/// Put everything in order after there were `n` blocks.
fn settle(f: &mut Func, n: usize, twins: &[(Value, Value)]) -> bool {
    if f.blocks.len() == n { return false }
    reorder(f);
    if !twins.is_empty() { repair(f, twins) }
    true
}
