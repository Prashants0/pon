//! The first turn of a loop, in a copy of its own before the loop.
//!
//! A check or a read of memory whose operands do not change in the loop, but
//! that stands behind something that can end the program, cannot be moved out:
//! the program could then end in another way. Once the first turn has been
//! made, though, the check has passed and the value is known, and `walk`
//! removes both from the turns that follow. In `s += a[i][k] * b[k][j]` that
//! is finding and checking row `i` of `a`.
use crate::cfg::*;
use crate::promote::Rename;
use tovi_ssa::{Block, BlockId, Func, Op, Value};

/// Nodes and blocks of a loop that is copied, and nodes copied in one function.
const MAX_NODES: usize = 64;
const MAX_BLOCKS: usize = 16;
const MAX_ALL: usize = 400;

/// Bound the search, expansion of one loop and total growth across rounds.
const MAX_LOOPS: usize = 32;
const MAX_TURNS: i128 = 8;
const MAX_EXPANSION: usize = 300;
pub const UNROLL_BUDGET: usize = 1200;
pub const UNROLL_ROUNDS: usize = 3;

/// Peel the innermost loops around the given nodes. Returns whether there were any.
pub fn peel(f: &mut Func, wanted: &[Value]) -> bool {
    if wanted.is_empty() { return false }
    let n = f.blocks.len();
    let preds = Preds::new(f);
    let loops = Loops::new(n, &preds, &Dom::new(n, &preds));
    let mut bodies: Vec<Vec<u32>> = vec![vec![]; loops.header.len()];
    for (b, bl) in f.blocks.iter().enumerate() {
        let l = loops.of[b];
        if l != NONE && bl.nodes.iter().any(|v| wanted.contains(v)) && !loops.parent.contains(&l) { bodies[l as usize].push(b as u32) }
    }
    let mut left = MAX_ALL;
    // For each value its copy.
    let mut twin = vec![Value(NONE); f.nodes.len()];
    for (l, body) in bodies.iter_mut().enumerate() {
        if body.is_empty() { continue }
        *body = (0..n as u32).filter(|&b| loops.of[b as usize] == l as u32).collect();
        let size: usize = body.iter().map(|&b| f.blocks[b as usize].nodes.len()).sum();
        if body.len() > MAX_BLOCKS || size > MAX_NODES.min(left) { body.clear(); continue }
        left -= size;
        copy(f, preds.of(loops.header[l] as usize), loops.header[l], body, &mut twin);
    }
    if left == MAX_ALL { return false }
    reorder(f);
    let twins: Vec<(Value, Value)> = twin.iter().enumerate().filter(|t| t.1.0 != NONE).map(|(v, t)| (Value(v as u32), *t)).collect();
    repair(f, &twins, false);
    true
}

pub(crate) fn copy(f: &mut Func, incoming: &[u32], header: u32, body: &[u32], twin: &mut [Value]) {
    let first = f.blocks.len() as u32;
    let place = |b: u32| body.iter().position(|&x| x == b).map(|i| first + i as u32);
    let map = |twin: &[Value], v: Value| match twin.get(v.0 as usize) { Some(&t) if t.0 != NONE => t, _ => v };
    for &b in body {
        let Block { params, nodes, .. } = &f.blocks[b as usize];
        let mut new = Block { params: vec![], nodes: Vec::with_capacity(nodes.len()), ..f.blocks[b as usize].clone() };
        for (list, out) in [(params, &mut new.params), (nodes, &mut new.nodes)] {
            for &v in list {
                f.nodes.push(f.nodes[v.0 as usize]);
                let t = Value(f.nodes.len() as u32 - 1);
                twin[v.0 as usize] = t;
                out.push(t);
            }
        }
        f.blocks.push(new);
    }
    // All of them have copies now.
    for i in 0..body.len() {
        let bl = &mut f.blocks[first as usize + i];
        for v in &bl.nodes {
            let op = &mut f.nodes[v.0 as usize].op;
            own_args(op, &mut f.pool);
            map_operands(op, &mut f.pool, |v| map(twin, v));
        }
        map_term(&mut bl.term, |v| map(twin, v));
        // The next turn is the loop's.
        for e in edges_mut(&mut bl.term) { if e.to.0 != header && let Some(b) = place(e.to.0) { e.to = BlockId(b) } }
    }
    let Some(entry) = place(header) else { return };
    for &e in incoming {
        if body.contains(&(e / 2)) { continue }
        if let Some(e) = edges_mut(&mut f.blocks[e as usize / 2].term).nth(e as usize % 2) { e.to = BlockId(entry) }
    }
}

/// A value of which there are copies, given as (value, copy), may come from any of them where
/// it does not dominate any more, or outside of its block if copies go `back` to blocks that it
/// dominates. The blocks must be in reverse postorder.
pub fn repair(f: &mut Func, twins: &[(Value, Value)], back: bool) {
    let n = f.blocks.len();
    let preds = Preds::new(f);
    let dom = Dom::new(n, &preds);
    let mut home = vec![NONE; f.nodes.len()];
    for (b, bl) in f.blocks.iter().enumerate() { for v in bl.params.iter().chain(&bl.nodes) { home[v.0 as usize] = b as u32 } }
    let mut copied = vec![false; f.nodes.len()];
    for t in twins { copied[t.0.0 as usize] = true }
    // The block that it stood in may be gone.
    let strayed = |v: Value, b: usize| copied.get(v.0 as usize) == Some(&true) && { let h = home[v.0 as usize]; h == NONE || if back { h as usize != b } else { !dom.dominates(h as usize, b) } };
    // Variables for those that are used where they no longer dominate.
    let mut var = vec![NONE; f.nodes.len()];
    let mut list: Vec<Value> = vec![];
    for (b, bl) in f.blocks.iter().enumerate() {
        let mut each = |v: Value| if strayed(v, b) && var[v.0 as usize] == NONE { var[v.0 as usize] = list.len() as u32; list.push(v) };
        for &v in &bl.nodes { f.node(v).op.operands(&f.pool, &mut each) }
        for_term(&bl.term, each);
    }
    if list.is_empty() { return }
    let mut r = Rename::new(f, preds, list.iter().map(|&v| f.ty(v)).collect());
    for (v, copy) in list.iter().map(|v| (*v, *v)).chain(twins.iter().copied()) {
        let (i, h) = (var[v.0 as usize], home[copy.0 as usize]);
        if i != NONE && h != NONE { r.defs.set(h, i, copy) }
    }
    for b in 0..n {
        let nodes = std::mem::take(&mut r.f.blocks[b].nodes);
        let mut term = std::mem::replace(&mut r.f.blocks[b].term, tovi_ssa::Term::Unreachable);
        for &v in &nodes {
            let mut op = r.f.nodes[v.0 as usize].op;
            let mut pool = std::mem::take(&mut r.f.pool);
            map_operands(&mut op, &mut pool, |v| if strayed(v, b) { r.read(b as u32, var[v.0 as usize], 0) } else { v });
            r.f.pool = pool;
            r.f.nodes[v.0 as usize].op = op;
        }
        map_term(&mut term, |v| if strayed(v, b) { r.read(b as u32, var[v.0 as usize], 0) } else { v });
        (r.f.blocks[b].nodes, r.f.blocks[b].term) = (nodes, term);
    }
    r.finish(vec![]);
}

/// Estimate a trip count for copying only. Keep every test and the original
/// loop: a break can win, a step can miss the limit, or the index can wrap.
/// Simplification removes the remaining loop when the last test folds.
fn turns(f: &Func, preds: &Preds, h: usize, body: &[u32]) -> Option<usize> {
    use tovi_ir::{BinOp, CmpOp};
    use tovi_ssa::{Term, interp::wide};
    let constant = |v| match f.node(v).op { Op::Const(c) => Some(wide(f.ty(v), c)), _ => None };
    for (k, &p) in f.blocks[h].params.iter().enumerate() {
        if !f.ty(p).is_int() { continue }
        let mut start = None;
        let mut next = None;
        if !preds.of(h).iter().all(|&e| {
            let arg = edge(f, e).args[k];
            let slot = if body.contains(&(e / 2)) { &mut next } else { &mut start };
            *slot.get_or_insert(arg) == arg
        }) { continue }
        let (Some(from), Some(next)) = (start.and_then(constant), next) else { continue };
        // A two-turn loop can already pass the constant 1 on its back edge.
        if constant(next) == Some(from + 1) && body.iter().any(|&b| {
            let Term::Branch { cond, .. } = f.blocks[b as usize].term else { return false };
            let Op::Cmp { op: CmpOp::Eq | CmpOp::Ne, a, b } = f.node(cond).op else { return false };
            // `i + 1 == 2` may have become `i == 0`.
            a == p && constant(b) == Some(from) || b == next && matches!(f.node(a).op, Op::Bin { op: BinOp::Add, a, b, .. } if a == p && constant(b) == Some(1))
        }) { return Some(2) }
        let Op::Bin { op: BinOp::Add, a, b, .. } = f.node(next).op else { continue };
        let Some(step) = constant(b) else { continue };
        if a != p || step <= 0 { continue }
        for &b in body {
            let Term::Branch { cond, then, els } = &f.blocks[b as usize].term else { continue };
            if body.contains(&then.to.0) == body.contains(&els.to.0) { continue }
            let Op::Cmp { op: CmpOp::Lt | CmpOp::Ge | CmpOp::Ne | CmpOp::Eq, a, b } = f.node(*cond).op else { continue };
            if a != p && a != next { continue }
            let Some(end) = constant(b) else { continue };
            let count = (end - from + step - 1) / step;
            if (1..=MAX_TURNS).contains(&count) { return Some(count as usize) }
        }
    }
    None
}

/// Work inside out. Only copy loops where a constant index can expose a
/// load from a known address, or a store to one. Bound both the search and the expansion.
pub fn unroll(f: &mut Func, left: &mut usize) -> bool {
    let n = f.blocks.len();
    // Writes to a slot count as well: its parts can become values of their own.
    let opens = |f: &Func, b: &Block| b.nodes.iter().any(|&v| match f.node(v).op {
        Op::Load { .. } => true,
        Op::Store { addr, .. } => matches!(f.node(addr).op, Op::Bin { a, b, .. } if [a, b].iter().any(|&x| matches!(f.node(x).op, Op::SlotAddr(_)))),
        _ => false,
    });
    if *left == 0 || !f.blocks.iter().any(|b| opens(f, b)) { return false }
    let preds = Preds::new(f);
    let loops = Loops::new(n, &preds, &Dom::new(n, &preds));
    let mut done = vec![];
    let mut twins = vec![];
    for (l, &header) in loops.header.iter().enumerate().take(MAX_LOOPS) {
        if done.iter().any(|&d| loops.within(d, l as u32)) { continue }
        let body: Vec<_> = (0..n as u32).filter(|&b| loops.within(loops.of[b as usize], l as u32)).take(MAX_BLOCKS + 1).collect();
        if body.len() > MAX_BLOCKS { continue }
        let blocks = || body.iter().map(|&b| &f.blocks[b as usize]);
        let size: usize = blocks().map(|b| b.nodes.len() + b.params.len() + 1).sum();
        if size > MAX_EXPANSION || !blocks().any(|b| opens(f, b)) { continue }
        let Some(count) = turns(f, &preds, header as usize, &body) else { continue };
        if size * count > MAX_EXPANSION.min(*left) { continue }
        *left -= size * count;
        done.push(l as u32);
        let mut twin = vec![Value(NONE); f.nodes.len()];
        // Earlier loops may have added exits to this header. After the
        // first copy, only the previous copy's back edges need redirecting.
        let mut incoming = Preds::new(f).of(header as usize).to_vec();
        for turn in 0..count {
            let first = f.blocks.len();
            copy(f, &incoming, header, &body, &mut twin);
            if turn + 1 < count {
                incoming.clear();
                for b in first..f.blocks.len() {
                    for (side, e) in f.blocks[b].term.edges().enumerate() {
                        if e.to.0 == header { incoming.push((2 * b + side) as u32) }
                    }
                }
            }
            for &b in &body {
                let block = &f.blocks[b as usize];
                twins.extend(block.params.iter().chain(&block.nodes).map(|&v| (v, twin[v.0 as usize])));
            }
        }
    }
    if twins.is_empty() { return false }
    reorder(f);
    repair(f, &twins, false);
    true
}
