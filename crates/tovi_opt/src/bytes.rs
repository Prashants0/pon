//! Numbers that are put together from bytes in memory, or taken apart into them, as
//! `from_le_bytes` and `to_le_bytes` do: one wide load or store in place of one per byte.
//! The loads or stores stand in one block, in any order, with no other write in between.
use crate::cfg::{NONE, for_term};
use tovi_ir::{BinOp, Ty};
use tovi_ssa::{Func, Node, Op, Value};

/// The type of `n` bytes.
fn wide(n: usize) -> Option<Ty> { match n { 2 => Some(Ty::U16), 4 => Some(Ty::U32), 8 => Some(Ty::U64), _ => None } }

/// `x << 8 * n` or `x >> 8 * n` as (x, n), and anything else as itself and 0.
fn moved(f: &Func, v: Value, op: BinOp) -> (Value, usize) {
    if let Op::Bin { op: o, a, b, trap: false, .. } = f.node(v).op && o == op && let Op::Const(c) = f.node(b).op && c % 8 == 0 && c < f.ty(v).bits() as u64 { return (a, c as usize / 8) }
    (v, 0)
}

fn sum(op: &Op) -> Option<(Value, Value)> {
    match *op { Op::Bin { op: BinOp::Or | BinOp::Add | BinOp::Xor, a, b, trap: false, .. } => Some((a, b)), _ => None }
}

/// The bytes that `v` is the sum of, as the loads in the order of their weight. Sums on the way go into `inner`.
fn parts(f: &Func, v: Value, uses: &[u32], inner: &mut Vec<Value>) -> Option<Vec<Value>> {
    let mut out = [None; 8];
    let (mut n, mut work) = (0, vec![v]);
    while let Some(x) = work.pop() {
        if let Some((a, b)) = sum(&f.node(x).op) && (x == v || uses[x.0 as usize] == 1) {
            work.extend([a, b]);
            inner.push(x);
            if work.len() > 8 { return None }
            continue;
        }
        let (x, i) = moved(f, x, BinOp::Shl);
        let Op::Cast(load) = f.node(x).op else { return None };
        if f.ty(load) != Ty::U8 || !matches!(f.node(load).op, Op::Load { .. }) || out[i].replace(load).is_some() { return None }
        n += 1;
    }
    out[..n].iter().copied().collect()
}

/// Returns whether anything changed.
pub fn bytes(f: &mut Func) -> bool {
    let two = |f: &Func, b: usize, is: &dyn Fn(Value) -> bool| f.blocks[b].nodes.iter().filter(|&&v| is(v)).nth(1).is_some();
    let mut any = false;
    if (0..f.blocks.len()).any(|b| two(f, b, &|v| f.ty(v) == Ty::U8 && matches!(f.node(v).op, Op::Load { .. }))) { any |= join_loads(f) }
    for b in 0..f.blocks.len() {
        if two(f, b, &|v| matches!(f.node(v).op, Op::Store { a, .. } if f.ty(a) == Ty::U8)) { any |= join_stores(f, b) }
    }
    any
}

/// Put nodes behind the given places in a block, and leave out those that are NONE.
fn insert(f: &mut Func, b: usize, mut new: Vec<(usize, Value)>) {
    new.sort();
    let mut new = new.into_iter().peekable();
    let old = std::mem::take(&mut f.blocks[b].nodes);
    let mut nodes = Vec::with_capacity(old.len() + new.len());
    for (at, v) in old.into_iter().enumerate() {
        if v.0 != NONE { nodes.push(v) }
        while let Some((_, v)) = new.next_if(|n| n.0 == at) { nodes.push(v) }
    }
    f.blocks[b].nodes = nodes;
}

fn join_loads(f: &mut Func) -> bool {
    let mut uses = vec![0u32; f.nodes.len()];
    // The block of each node, and its place there.
    let mut home = vec![(0usize, 0usize); f.nodes.len()];
    let mut sums = vec![];
    for (b, bl) in f.blocks.iter().enumerate() {
        for (at, &v) in bl.nodes.iter().enumerate() {
            let op = &f.node(v).op;
            op.operands(&f.pool, |u| uses[u.0 as usize] += 1);
            if sum(op).is_some() { sums.push(v) }
            home[v.0 as usize] = (b, at);
        }
        for_term(&bl.term, |u| uses[u.0 as usize] += 1);
    }
    // Blocks, places and new loads.
    let mut new: Vec<(usize, usize, Value)> = vec![];
    // Parts of a sum that is done. They come after it, as this goes backwards.
    let mut done = vec![false; f.nodes.len()];
    for v in sums.into_iter().rev() {
        if done[v.0 as usize] { continue }
        let mut inner = vec![];
        let Some(list) = parts(f, v, &uses, &mut inner) else { continue };
        let Some(ty) = wide(list.len()) else { continue };
        let Op::Load { addr, off } = f.node(list[0]).op else { continue };
        if !(1..).zip(&list[1..]).all(|(k, x)| f.node(*x).op == Op::Load { addr, off: off.wrapping_add(k) }) { continue }
        let place = |x: &Value| home[x.0 as usize];
        let (b, last) = list.iter().map(place).max().unwrap();
        let (first_block, first) = list.iter().map(place).min().unwrap();
        if first_block != b || f.blocks[b].nodes[first..last].iter().any(|&n| f.node(n).op.writes()) { continue }
        let load = Value(f.nodes.len() as u32);
        f.nodes.push(Node { op: Op::Load { addr, off }, ty });
        f.nodes[v.0 as usize].op = Op::Cast(load);
        new.push((b, last, load));
        for x in inner { done[x.0 as usize] = true }
    }
    new.sort();
    for list in new.chunk_by(|x, y| x.0 == y.0) { insert(f, list[0].0, list.iter().map(|n| (n.1, n.2)).collect()) }
    !new.is_empty()
}

/// A store of byte `i` of `x`, at `nodes[at]`. That byte and the ones after it, `room` in all, are the low ones of `value`.
#[derive(Clone, Copy)]
struct Part { at: usize, addr: Value, off: i32, x: Value, i: usize, value: Value, room: usize }

fn join_stores(f: &mut Func, b: usize) -> bool {
    let mut nodes = std::mem::take(&mut f.blocks[b].nodes);
    // Wide stores and the places of the last ones they replace.
    let mut new: Vec<(usize, Value)> = vec![];
    let mut run: Vec<Part> = vec![];
    for at in 0..=nodes.len() {
        let mut part = None;
        if let Some(&v) = nodes.get(at) {
            let op = f.node(v).op;
            if let Op::Store { addr, off, a } = op && f.ty(a) == Ty::U8 && let Op::Cast(value) = f.node(a).op && f.ty(value).is_int() {
                let (mut x, i) = moved(f, value, BinOp::Shr);
                let mut room = f.ty(x).size() as usize - i;
                // Casts change nothing in the bytes that all types on the way have.
                while let Op::Cast(y) = f.node(x).op && f.ty(y).is_int() && f.ty(y).size() as usize > i { x = y; room = room.min(f.ty(x).size() as usize - i) }
                part = Some(if i == 0 { Part { at, addr, off, x, i, value: x, room: f.ty(x).size() as usize } } else { Part { at, addr, off, x, i, value, room } });
            } else if !op.has_effect(f.ty(v)) && !matches!(op, Op::Load { .. }) { continue }
        }
        if let (Some(p), Some(q)) = (&part, run.last()) && p.addr == q.addr && p.x == q.x { run.extend(part); continue }
        run.sort_by_key(|p| p.i);
        let mut list = &run[..];
        // The bytes must be next to each other, or two could be in the same place.
        if !list.windows(2).all(|w| w[1].i == w[0].i + 1 && w[1].off == w[0].off.wrapping_add(1)) { list = &[] }
        while let Some(p) = list.first() {
            let Some(n) = [8, 4, 2].into_iter().find(|&n| n <= list.len() && n <= p.room) else { break };
            let last = list[..n].iter().map(|p| p.at).max().unwrap();
            for p in &list[..n] { nodes[p.at] = Value(NONE) }
            let a = Value(f.nodes.len() as u32);
            f.nodes.push(Node { op: Op::Cast(p.value), ty: wide(n).unwrap() });
            f.nodes.push(Node { op: Op::Store { addr: p.addr, off: p.off, a }, ty: Ty::Unit });
            new.extend([(last, a), (last, Value(a.0 + 1))]);
            list = &list[n..];
        }
        run.clear();
        run.extend(part);
    }
    f.blocks[b].nodes = nodes;
    let any = !new.is_empty();
    if any { insert(f, b, new) }
    any
}
