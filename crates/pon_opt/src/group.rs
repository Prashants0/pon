//! Run complete groups before a counted loop. Always leave at least one
//! scalar turn, so even values used directly after the loop keep their defs.
use crate::cfg::*;
use pon_ir::{BinOp, CmpOp, Ty};
use pon_ssa::{Block, BlockId, Edge, Func, Loc, Node, Op, Packet, Term, Value};

/// `slot` is None if both have the same counter.
struct Zip { slot: Option<usize>, index: Value, end: Value }

struct Count {
    zip: Option<Zip>,
    index: Value, slot: usize, end: Value, loc: Loc, entry: u32, initial: Vec<Value>, next: Vec<Value>,
}

fn counted(f: &Func, h: usize, preds: &Preds) -> Option<Count> {
    let b = &f.blocks[h];
    let Term::Branch { cond, then, .. } = &b.term else { return None };
    let Op::Cmp { op: CmpOp::Lt, a: step, b: end } = f.node(*cond).op else { return None };
    let Op::Bin { op: BinOp::Add, a: index, b: one, trap: false, loc } = f.node(step).op else { return None };
    if f.ty(index) != Ty::Usize || f.node(one).op != Op::Const(1) || local(b, end) { return None }
    let slot = b.params.iter().position(|&v| v == index)?;
    if then.args[slot] != step || preds.of(h).len() != 2 { return None }
    let entry = *preds.of(h).iter().find(|&&e| e as usize / 2 != h)?;
    let initial = &edge(f, entry).args;
    if !matches!(f.node(initial[slot]).op, Op::Const(0 | 1)) { return None }
    Some(Count { zip: None, index, slot, end, loc, entry, initial: initial.clone(), next: then.args.clone() })
}

// An iterator checks for exhaustion before it loads the next item. For
// unrolling, treat the test and its single-entry body as one block. The
// original test still handles the tail, including an empty iterator.
fn iterator(f: &Func, h: usize, preds: &Preds) -> Option<(Block, Count)> {
    let header = &f.blocks[h];
    let Term::Branch { cond, then, els } = &header.term else { return None };
    if header.nodes != [*cond] || preds.of(h).len() != 2 { return None }
    let Op::Cmp { op, a, b } = f.node(*cond).op else { return None };
    let (index, end, body) = match op {
        CmpOp::Lt => (a, b, then.to), CmpOp::Ge => (a, b, els.to),
        CmpOp::Gt => (b, a, then.to), CmpOp::Le => (b, a, els.to),
        _ => return None,
    };
    let k = body.0 as usize;
    let b = &f.blocks[k];
    if k <= h || preds.of(k).len() != 1 || !b.params.is_empty() || b.nodes.len() > 20 { return None }
    let mut block = header.clone();
    block.nodes.extend_from_slice(&b.nodes);
    // A zip tests its second iterator after preparing the first address.
    // Both indices start at zero and advance once on every back edge.
    let (back, zip) = match &b.term {
        Term::Jump(back) if header.params.len() <= 2 => (back, None),
        Term::Branch { cond, then, .. } => {
            let Op::Cmp { op: CmpOp::Lt, a: other, b: limit } = f.node(*cond).op else { return None };
            let j = then.to.0 as usize;
            let rest = &f.blocks[j];
            if j <= k || preds.of(j).len() != 1 || !rest.params.is_empty() || rest.nodes.len() > 20 { return None }
            let Term::Jump(back) = &rest.term else { return None };
            let slot = if other == index { None } else { Some(header.params.iter().position(|&v| v == other)?) };
            if header.params.len() > 2 && slot.is_none() || f.ty(other) != Ty::Usize || local(&block, limit) || local(rest, limit) { return None }
            block.nodes.extend_from_slice(&rest.nodes);
            // Keep the second counter local for the invariance checks.
            if let Some(slot) = slot { block.params.remove(slot); block.nodes.push(other) }
            (back, Some(Zip { slot, index: other, end: limit }))
        }
        _ => return None,
    };
    if back.to.0 as usize != h || f.ty(index) != Ty::Usize || local(&block, end) { return None }
    let entry = *preds.of(h).iter().find(|&&e| e as usize / 2 < h)?;
    let mut initial = edge(f, entry).args.clone();
    let mut next = back.args.clone();
    let advances = |start, step, index| {
        let Op::Bin { op: BinOp::Add, a, b: one, trap: false, loc } = f.node(step).op else { return None };
        (a == index && f.node(one).op == Op::Const(1) && f.node(start).op == Op::Const(0)).then_some(loc)
    };
    if let Some(Zip { slot: Some(slot), index, .. }) = zip { advances(initial.remove(slot), next.remove(slot), index)?; }
    let slot = block.params.iter().position(|&v| v == index)?;
    let loc = advances(initial[slot], next[slot], index)?;
    Some((block, Count { zip, index, slot, end, loc, entry, initial, next }))
}

fn reduction(f: &Func, b: &Block, c: &Count) -> bool {
    // Only reassociate wrapping integer sums whose intermediate values
    // the loop never observes.
    if b.params.len() != 2 { return false }
    let sum = b.params[1 - c.slot];
    let next = c.next[1 - c.slot];
    if !f.ty(sum).is_int() || !b.nodes.contains(&next) { return false }
    let Op::Bin { op: BinOp::Add, a, b: rhs, trap: false, .. } = f.node(next).op else { return false };
    if (a == sum) == (rhs == sum) { return false }
    for &v in &b.nodes {
        if v == next { continue }
        let mut uses = false;
        f.node(v).op.operands(&f.pool, |x| uses |= x == sum || x == next);
        if uses { return false }
    }
    true
}

/// Two results of all items, as in a checksum, each of which takes so few steps that counting the turns takes as long.
fn two_results(f: &Func, b: &Block) -> bool {
    use BinOp::*;
    b.nodes.len() <= 10 && b.nodes.iter().any(|&v| matches!(f.node(v).op, Op::Load { .. })) && b.nodes.iter().all(|&v| match f.node(v).op {
        Op::Load { .. } | Op::Cast(_) | Op::Cmp { .. } | Op::Select { .. } => true,
        Op::Bin { op: Add | Sub | And | Or | Xor | Shl | Shr, trap: false, .. } => f.ty(v).is_int(),
        _ => false,
    })
}

fn local(b: &Block, v: Value) -> bool { b.params.contains(&v) || b.nodes.contains(&v) }

struct Build<'a> { f: &'a mut Func, at: usize, loc: Loc }
impl Build<'_> {
    fn put(&mut self, ty: Ty, op: Op) -> Value {
        let v = Value(self.f.nodes.len() as u32);
        self.f.nodes.push(Node { ty, op });
        let b = &mut self.f.blocks[self.at];
        if op == Op::Param { b.params.push(v) } else { b.nodes.push(v) }
        v
    }
    fn constant(&mut self, n: u64) -> Value { self.constant_of(Ty::Usize, n) }
    fn constant_of(&mut self, ty: Ty, n: u64) -> Value {
        let entry = &self.f.blocks[0];
        if let Some(&v) = entry.nodes.iter().find(|&&v| self.f.ty(v) == ty && self.f.node(v).op == Op::Const(n)) { return v }
        let at = self.at;
        self.at = 0;
        let v = self.put(ty, Op::Const(n));
        self.at = at;
        v
    }
    fn bin(&mut self, op: BinOp, a: Value, b: Value) -> Value {
        self.put(self.f.ty(a), Op::Bin { op, a, b, trap: false, loc: self.loc })
    }
    fn lt(&mut self, a: Value, b: Value) -> Value { self.put(Ty::Bool, Op::Cmp { op: CmpOp::Lt, a, b }) }
}

// Byte increment of a linear address. Compute it once per group and use
// immediate offsets for the other loads. Arithmetic wraps at pointer width.
fn strides(f: &Func, b: &Block, i: Value) -> Vec<(Value, u64)> {
    let mut out = vec![(i, 1u64)];
    for &v in &b.nodes {
        let get = |x| if local(b, x) { out.iter().find(|p| p.0 == x).map(|p| p.1) } else { Some(0) };
        if f.ty(v) != Ty::Usize { continue }
        if let Op::Bin { op, a, b, trap: false, .. } = f.node(v).op && let Some(x) = get(a) {
            let d = match (op, f.node(b).op) {
                (BinOp::Add, _) => if let Some(y) = get(b) { x.wrapping_add(y) } else { continue },
                (BinOp::Mul, Op::Const(y)) => x.wrapping_mul(y),
                (BinOp::Shl, Op::Const(y)) => x.wrapping_shl(y as u32),
                _ => continue,
            };
            out.push((v, d));
        }
    }
    out
}

fn covered(b: &Block, c: &Count, op: Op) -> Option<Value> {
    if let Op::Bounds { index, len, .. } = op && index == c.index && !local(b, len) { Some(len) } else { None }
}

fn unroll(g: &mut Build, b: &Block, c: &Count, mut args: Vec<Value>, width: usize, sum: bool) -> Vec<Value> {
    let stride = strides(g.f, b, c.index);
    let mut first = vec![];
    let mut loads = vec![];
    let mut terms = vec![];
    for lane in 0..width {
        let mut map: Vec<_> = b.params.iter().copied().zip(args).collect();
        let lookup = |m: &[(Value, Value)], x| m.iter().find(|p| p.0 == x).map_or(x, |p| p.1);
        for &v in &b.nodes {
            let Node { ty, mut op } = *g.f.node(v);
            if covered(b, c, op).is_some() { continue }
            let old = op;
            map_operands(&mut op, &mut [], |x| lookup(&map, x));
            if lane != 0 && let Op::Load { addr, off } | Op::Store { addr, off, .. } = old
                && let Some(&(_, d)) = stride.iter().find(|p| p.0 == addr)
                && let Ok(to) = i32::try_from(off as i128 + d as i128 * lane as i128) {
                if let Op::Load { addr: a, off } | Op::Store { addr: a, off, .. } = &mut op { (*a, *off) = (lookup(&first, addr), to) }
            }
            if sum && v == c.next[1 - c.slot] {
                let Op::Bin { a, b: rhs, .. } = op else { unreachable!() };
                terms.push(if a == map[1 - c.slot].1 { rhs } else { a });
                map.push((v, map[1 - c.slot].1));
                continue;
            }
            // Neighbouring windows often read the same element at different offsets.
            if let Op::Store { .. } = op { loads.clear() }
            if let Op::Load { .. } = op {
                if let Some(&(_, _, prev)) = loads.iter().find(|&&(t, o, _)| t == ty && o == op) {
                    map.push((v, prev));
                    continue;
                }
            }
            let value = g.put(ty, op);
            if matches!(op, Op::Load { .. }) { loads.push((ty, op, value)) }
            map.push((v, value));
        }
        args = c.next.iter().map(|&x| lookup(&map, x)).collect();
        if lane == 0 { first = map }
    }
    if sum {
        // Add independent pairs first, then update the running sum once.
        debug_assert!(terms.len().is_power_of_two());
        while terms.len() > 1 {
            for i in 0..terms.len() / 2 {
                terms[i] = g.bin(BinOp::Add, terms[2 * i], terms[2 * i + 1]);
            }
            terms.truncate(terms.len() / 2);
        }
        let i = 1 - c.slot;
        args[i] = g.bin(BinOp::Add, args[i], terms[0]);
    }
    args
}

/// Is `from` less than `end` whenever edge `entry` is taken, as the last branch before it says?
fn begins(f: &Func, preds: &Preds, entry: u32, from: Value, end: Value) -> bool {
    if let (Op::Const(a), Op::Const(b)) = (f.node(from).op, f.node(end).op) { return a < b && b <= i32::MAX as u64 }
    let mut sure = entry;
    while let (Term::Jump(_), &[e]) = (&f.blocks[sure as usize / 2].term, preds.of(sure as usize / 2)) { sure = e }
    let Term::Branch { cond, then: yes, els: no } = &f.blocks[sure as usize / 2].term else { return false };
    let Op::Cmp { op, a: left, b: right } = f.node(*cond).op else { return false };
    let less = match (op, sure & 1) {
        (CmpOp::Lt, 0) | (CmpOp::Ge, 1) => (left, right), (CmpOp::Gt, 0) | (CmpOp::Le, 1) => (right, left),
        _ => return false,
    };
    less == (from, end) && yes.to != no.to
}

/// `(0..n)` with an `n` of another type than `usize` fills a list, and the length of the list counts too. Let only that one
/// count, from zero to the number of turns: the other one is a sum with it, or with its lower half.
fn halves(f: &mut Func) -> bool {
    let (n, mut preds) = (f.blocks.len(), None);
    for h in 1..n {
        let b = &f.blocks[h];
        let Term::Branch { cond, then, .. } = &b.term else { continue };
        if then.to.0 as usize != h || b.params.len() < 2 || b.params.len() > 3 { continue }
        let Op::Cmp { op: CmpOp::Lt, a: last, b: end } = f.node(*cond).op else { continue };
        if !matches!(f.ty(end), Ty::U32 | Ty::I32 | Ty::U64 | Ty::I64) || local(b, end) || !local(b, *cond) { continue }
        let by_one = |slot: usize| {
            let Op::Bin { op: BinOp::Add, a, b: one, trap: false, .. } = f.node(then.args[slot]).op else { return false };
            a == b.params[slot] && f.node(one).op == Op::Const(1)
        };
        let Some(short) = then.args.iter().position(|&v| v == last).filter(|&k| by_one(k)) else { continue };
        let Some(long) = (0..b.params.len()).find(|&k| f.ty(b.params[k]) == Ty::Usize && by_one(k)) else { continue };
        let around = preds.get_or_insert_with(|| Preds::new(f));
        let &[x, y] = around.of(h) else { continue };
        let entry = if x as usize / 2 == h { y } else { x };
        let first = &edge(f, entry).args;
        let (from, test, next, count) = (first[short], *cond, then.args[long], b.params[long]);
        if f.node(first[long]).op != Op::Const(0) || !begins(f, around, entry, from, end) { continue }
        let mut seen = false;
        for &v in &b.nodes { f.node(v).op.operands(&f.pool, |x| seen |= x == test); }
        if seen || then.args.contains(&test) { continue }

        let (ty, now) = (f.ty(end), b.params[short]);
        let Op::Bin { loc, .. } = f.node(last).op else { unreachable!() };
        let (mut args, at) = (first.clone(), f.blocks.len());
        args.remove(short);
        *edges_mut(&mut f.blocks[entry as usize / 2].term).nth(entry as usize % 2).unwrap() = Edge { to: BlockId(at as u32), args: vec![] };
        f.blocks.push(Block { params: vec![], nodes: vec![], term: Term::Jump(Edge { to: BlockId(h as u32), args }), loop_depth: 0 });
        let mut g = Build { f, at, loc };
        let zero = g.f.node(from).op == Op::Const(0);
        let mut turns = if zero { end } else { g.bin(BinOp::Sub, end, from) };
        if ty == Ty::I32 { turns = g.put(Ty::U32, Op::Cast(turns)) } // not with a sign
        let turns = g.put(Ty::Usize, Op::Cast(turns));
        let Func { blocks, nodes, .. } = &mut *f;
        let b = &mut blocks[h];
        if let Term::Branch { then, .. } = &mut b.term { then.args.remove(short); }
        b.params.remove(short);
        let half = if zero { now } else { nodes.push(Node { ty, op: Op::Cast(count) }); Value(nodes.len() as u32 - 1) };
        if !zero { nodes[now.0 as usize].op = Op::Bin { op: BinOp::Add, a: from, b: half, trap: false, loc }; b.nodes.insert(0, now); }
        else { nodes[now.0 as usize].op = Op::Cast(count) }
        b.nodes.insert(0, half);
        nodes[test.0 as usize].op = Op::Cmp { op: CmpOp::Lt, a: next, b: turns };
        b.nodes.retain(|&v| v != test);
        b.nodes.push(test);
        preds = None;
    }
    if f.blocks.len() == n { return false }
    reorder(f);
    crate::clean::dead(f);
    true
}

/// A loop that reads from one place on and writes from another one on has a counter for each: where an iterator is, and
/// the length of the list that takes its items. Give it one counter that begins at zero, and the addresses of the first
/// items. What the counters are after the loop is known before it.
fn align(f: &mut Func) -> bool {
    struct Counter { slot: usize, now: Value, from: Value, next: Value }
    let (n, mut preds) = (f.blocks.len(), None);
    for h in 1..n {
        let b = &f.blocks[h];
        let Term::Branch { cond: test, then, .. } = &b.term else { continue };
        if then.to.0 as usize != h || b.nodes.len() > 20 || b.params.len() > 3 { continue }
        let Op::Cmp { op: CmpOp::Lt, a: last, b: end } = f.node(*test).op else { continue };
        if f.ty(end) != Ty::Usize || local(b, end) || !local(b, *test) { continue }
        let around = preds.get_or_insert_with(|| Preds::new(f));
        let &[x, y] = around.of(h) else { continue };
        let entry = if x as usize / 2 == h { y } else { x };
        let first = &edge(f, entry).args;
        let counters: Vec<_> = (0..b.params.len()).filter_map(|slot| {
            let (now, next) = (b.params[slot], then.args[slot]);
            let Op::Bin { op: BinOp::Add, a, b: one, trap: false, .. } = f.node(next).op else { return None };
            (f.ty(now) == Ty::Usize && a == now && f.node(one).op == Op::Const(1)).then_some(Counter { slot, now, from: first[slot], next })
        }).collect();
        let Some(main) = counters.iter().position(|c| c.next == last) else { continue };
        let from = counters[main].from;
        if counters.len() < 2 && matches!(f.node(from).op, Op::Const(_)) { continue }
        // There is a turn to do.
        if !begins(f, around, entry, from, end) { continue }
        // All that the counters are for is to lead to items.
        let counter = |v| counters.iter().find(|c| c.now == v);
        let offset = |v: Value| match f.node(v).op {
            Op::Bin { op: BinOp::Shl, a, b: by, trap: false, .. } if local(b, v) => match f.node(by).op { Op::Const(by) => Some((counter(a)?.from, by)), _ => None },
            _ => Some((counter(v)?.from, 0)),
        };
        let mut places = vec![];
        let mut items = false;
        let fits = b.nodes.iter().all(|&v| {
            let op = f.node(v).op;
            if v == *test || counters.iter().any(|c| c.next == v) || offset(v).is_some() { return true }
            if let Op::Bin { op: BinOp::Add, a, b: to, trap: false, loc } = op {
                for (to, from) in [(a, to), (to, a)] {
                    if !local(b, to) && let Some((from, by)) = offset(from) { places.push((v, to, from, by, loc)); return true }
                }
            }
            items |= matches!(op, Op::Load { .. } | Op::Store { .. });
            let mut other = false;
            op.operands(&f.pool, |x| other |= offset(x).is_some() || counters.iter().any(|c| c.next == x));
            !other && (matches!(op, Op::Load { .. } | Op::Store { .. } | Op::Cast(_) | Op::Cmp { .. } | Op::Select { .. })
                || matches!(op, Op::Bin { trap: false, .. }) && !op.has_effect(f.ty(v)))
        });
        let mut later = false;
        for (k, o) in f.blocks.iter().enumerate() {
            let mut see = |v| later |= offset(v).is_some();
            if k != h { for &v in &o.nodes { f.node(v).op.operands(&f.pool, &mut see) } }
            for_term(&o.term, see);
        }
        // Nor does another value keep one for the next turn.
        later |= then.args.iter().enumerate().any(|(k, &v)| counters.iter().any(|c| c.next == v && c.slot != k));
        if !fits || later || !items { continue }

        let Op::Bin { loc, .. } = f.node(last).op else { unreachable!() };
        let (test, i) = (*test, counters[main].now);
        let (mut args, at) = (first.clone(), f.blocks.len());
        *edges_mut(&mut f.blocks[entry as usize / 2].term).nth(entry as usize % 2).unwrap() = Edge { to: BlockId(at as u32), args: vec![] };
        f.blocks.push(Block { params: vec![], nodes: vec![], term: Term::Unreachable, loop_depth: 0 });
        let mut g = Build { f, at, loc };
        let is_zero = |g: &Build, v: Value| g.f.node(v).op == Op::Const(0);
        let turns = if is_zero(&g, from) { end } else { g.bin(BinOp::Sub, end, from) };
        let mut offsets: Vec<(u64, Value)> = vec![(0, i)];
        for (v, to, from, by, loc) in places {
            let shift = g.constant_of(Ty::U64, by);
            let start = if by == 0 || is_zero(&g, from) { from } else { g.bin(BinOp::Shl, from, shift) };
            let base = if is_zero(&g, from) { to } else { g.bin(BinOp::Add, to, start) };
            let k = offsets.iter().position(|o| o.0 == by).unwrap_or_else(|| {
                g.at = h;
                offsets.push((by, g.bin(BinOp::Shl, i, shift)));
                g.f.blocks[h].nodes.rotate_right(1);
                g.at = at;
                offsets.len() - 1
            });
            g.f.nodes[v.0 as usize].op = Op::Bin { op: BinOp::Add, a: base, b: offsets[k].1, trap: false, loc };
        }
        let after: Vec<_> = counters.iter().enumerate().map(|(k, c)| (c.next, if k == main { end } else if is_zero(&g, c.from) { turns } else { g.bin(BinOp::Add, c.from, turns) })).collect();
        args[counters[main].slot] = g.constant(0);
        let new = |v| after.iter().find(|a| a.0 == v).map_or(v, |a| a.1);
        let Func { blocks, nodes, pool, .. } = &mut *g.f;
        for (k, o) in blocks.iter_mut().enumerate() {
            if k != h { for &v in &o.nodes { map_operands(&mut nodes[v.0 as usize].op, pool, new) } map_term(&mut o.term, new) }
            else if let Term::Branch { els, .. } = &mut o.term { els.args.iter_mut().for_each(|v| *v = new(*v)) }
        }
        nodes[test.0 as usize].op = Op::Cmp { op: CmpOp::Lt, a: last, b: turns };
        let Block { params, term: Term::Branch { then, .. }, .. } = &mut blocks[h] else { unreachable!() };
        for c in counters.iter().enumerate().rev().filter(|&(k, _)| k != main).map(|(_, c)| c.slot) { args.remove(c); then.args.remove(c); params.remove(c); }
        blocks[at].term = Term::Jump(Edge { to: BlockId(h as u32), args });
        preds = None;
    }
    if f.blocks.len() == n { return false }
    reorder(f);
    crate::clean::dead(f);
    true
}

/// `pairs`: numbers are counted in two packets at once.
pub fn group(f: &mut Func, pairs: bool) -> bool {
    let aligned = halves(f) | align(f);
    let n = f.blocks.len();
    let mut preds = None;
    let mut budget = 256;
    for h in 1..n {
        let b = &f.blocks[h];
        let Term::Branch { then, .. } = &b.term else { continue };
        if b.params.len() == 3 && b.nodes.len() == 1 && matches!(f.node(b.nodes[0]).op, Op::Cmp { op: CmpOp::Eq, .. }) {
            chunks(f, h, preds.get_or_insert_with(|| Preds::new(f)), &mut budget);
            continue
        }
        if b.nodes.len() > 20 || b.params.len() > 3 { continue }
        let iterator_loop = then.to.0 as usize != h;
        let pair;
        let (b, c, vector) = if !iterator_loop {
            let Some(c) = counted(f, h, preds.get_or_insert_with(|| Preds::new(f))) else { continue };
            let vector = plan(f, b, &c);
            (b, c, vector)
        } else {
            if b.nodes.len() != 1 || b.params.is_empty() { continue }
            let Some((block, c)) = iterator(f, h, preds.get_or_insert_with(|| Preds::new(f))) else { continue };
            pair = block;
            let vector = plan(f, &pair, &c);
            (&pair, c, vector)
        };
        if c.zip.is_some() && vector.is_none() { continue }
        let sum = vector.is_none() && reduction(f, b, &c);
        if iterator_loop && vector.is_none() && !sum { continue }
        let two = !iterator_loop && b.params.len() == 3 && two_results(f, b);
        // One item of a list after the other
        let fills = vector.is_none() && !iterator_loop && b.params.len() == 1 && b.nodes.iter().filter(|&&v| matches!(f.node(v).op, Op::Store { .. })).count() == 1;
        if !iterator_loop && b.params.len() > 2 && !two { continue }
        if vector.is_none() && !two && !fills && (!sum && !b.nodes.iter().any(|&v| f.ty(v).is_float() && matches!(f.node(v).op, Op::Bin { op: BinOp::Add, .. }))
            || !b.nodes.iter().any(|&v| matches!(f.node(v).op, Op::Load { .. }))
            || !b.nodes.iter().all(|&v| matches!(f.node(v).op, Op::Load { .. } | Op::Bin { trap: false, .. } | Op::Bounds { .. } | Op::Cmp { .. } | Op::Select { .. }))) { continue }
        if fills && !b.nodes.iter().all(|&v| { let op = f.node(v).op; matches!(op, Op::Load { .. } | Op::Store { .. } | Op::Cast(_) | Op::Cmp { .. } | Op::Select { .. }) || matches!(op, Op::Bin { trap: false, .. }) && !op.has_effect(f.ty(v)) }) { continue }
        let width = if let Some(p) = &vector { p.width(f, b, &c, pairs) } else if fills { 2 } else if two || b.nodes.iter().any(|&v| matches!(f.node(v).op, Op::Bounds { .. })) { 4 } else { 8 };
        // Forming the increasing index vector takes several instructions.
        // Use twice as many lanes after the first group if enough remain.
        // A peeled first iteration leaves a counter starting at one.
        // The wide indexed reduction builds its first group at zero.
        let start = (f.node(c.initial[c.slot]).op == Op::Const(1)) as u64;
        let wide = start == 0 && vector.as_ref().is_some_and(|p| !p.kind.stores()
            && p.expr.is_some_and(|e| e.0.contains(&pon_ssa::Lane::Index)))
            && !matches!(f.node(c.end).op, Op::Const(n) if n <= 24);
        // Runs of four packets, and then single ones
        let runs = vector.as_ref().is_some_and(|p| p.runs && !matches!(f.node(c.end).op, Op::Const(n) if n <= 80 / p.lane.size() as u64));
        let cost = if wide { 96 } else if runs { 64 } else if vector.is_some() { 32 } else { width * b.nodes.len() + 16 };
        let short = |end| matches!(f.node(end).op, Op::Const(x) if x <= width as u64 + start);
        if cost > budget || short(c.end) || c.zip.as_ref().is_some_and(|z| short(z.end)) { continue }
        budget -= cost;
        let b = b.clone();
        let guard = f.blocks.len();
        let tail = BlockId(h as u32);
        let entry = edges_mut(&mut f.blocks[c.entry as usize / 2].term).nth(c.entry as usize % 2).unwrap();
        entry.to = BlockId(guard as u32);
        entry.args.clear();
        // A short loop goes to its own turns after one test, before it is asked if the two places overlap.
        let apart = !wide && !runs && vector.as_ref().is_some_and(Plan::overlaps) && !matches!(f.node(c.end).op, Op::Const(_));
        let blocks = if wide { 6 } else if runs { 5 } else { 2 + apart as usize };
        for _ in 0..blocks { f.blocks.push(Block { params: vec![], nodes: vec![], term: Term::Unreachable, loop_depth: 0 }) }
        let mut g = Build { f, at: guard, loc: c.loc };
        let mut end = c.end;
        if let Some(z) = &c.zip && z.end != end {
            let cond = g.lt(z.end, end);
            end = g.put(Ty::Usize, Op::Select { cond, a: z.end, b: end });
        }
        for &v in &b.nodes {
            if let Some(len) = covered(&b, &c, g.f.node(v).op) {
                let cond = g.lt(len, end);
                end = g.put(Ty::Usize, Op::Select { cond, a: len, b: end });
            }
        }
        let tail_edge = |mut args: Vec<Value>| {
            if let Some(slot) = c.zip.as_ref().and_then(|z| z.slot) { args.insert(slot, args[c.slot]); }
            Edge { to: tail, args }
        };
        if wide {
            vector.as_ref().unwrap().indexed_sum(&mut g, &b, &c, end, tail_edge);
            continue
        }
        if runs {
            vector.as_ref().unwrap().in_runs(&mut g, &b, &c, end, start, tail_edge);
            continue
        }
        let body = BlockId((guard + 1 + apart as usize) as u32);
        let step = g.constant(width as u64);
        // A group and a turn for the tail, in the form that `pon_emit` expects.
        let least = g.constant(start + width as u64 + 1);
        let cond = g.put(Ty::Bool, Op::Cmp { op: CmpOp::Ge, a: end, b: least });
        if apart {
            g.f.blocks[guard].term = Term::Branch { cond, then: Edge { to: BlockId(guard as u32 + 1), args: vec![] }, els: tail_edge(c.initial.clone()) };
            g.at += 1;
        }
        let cond = if let Some(p) = &vector { p.guard(&mut g, (!apart).then_some(cond)).unwrap_or(cond) } else { cond };
        let stop = g.bin(BinOp::Sub, end, step);
        g.f.blocks[g.at].term = Term::Branch { cond, then: Edge { to: body, args: c.initial.clone() }, els: tail_edge(c.initial.clone()) };
        g.at += 1;
        let args: Vec<_> = b.params.iter().map(|&v| g.put(g.f.ty(v), Op::Param)).collect();
        let i = args[c.slot];
        let mut args = if let Some(p) = vector { p.emit(&mut g, &c, args, width) } else { unroll(&mut g, &b, &c, args, width, sum) };
        let next = g.bin(BinOp::Add, i, step);
        args[c.slot] = next;
        let cond = g.lt(next, stop);
        g.f.blocks[g.at].term = Term::Branch { cond, then: Edge { to: body, args: args.clone() }, els: tail_edge(args) };
    }
    if f.blocks.len() == n { return aligned }
    reorder(f);
    crate::clean::dead(f);
    true
}

// A map has one store and no carried value. A reduction has one carried
// integer and no store. Accept only addresses base + index * sizeof(lane).
struct Plan { expr: Option<pon_ssa::Expr>, kind: Packet, lane: Ty, base: Value, other: Option<Value>, right: Option<Value>, /** The back ends make one thing of four packets. */ runs: bool }

// Keep one expression inside a packet. A is the destination or first
// source. B and C can each hold another address or a loop invariant.
fn expression(f: &Func, block: &Block, c: &Count, store: Option<(Value, Value)>,
              base: impl Fn(Value, Ty) -> Option<Value>) -> Option<Plan> {
    use pon_ssa::{Expr, Lane::*};
    let (root, mut first) = if let Some((addr, x)) = store {
        if block.params.len() != 1 { return None }
        (x, Some(base(addr, f.ty(x))?))
    } else {
        if !reduction(f, block, c) { return None }
        let Op::Bin { a, b, .. } = f.node(c.next[1 - c.slot]).op else { return None };
        (if a == block.params[1 - c.slot] { b } else { a }, None)
    };
    let lane = f.ty(root);
    if !local(block, root) || !matches!(f.node(root).op, Op::Bin { .. }) { return None }
    let mut inputs = [None; 2];
    let mut code = [End; 7];
    let mut todo = vec![(root, false)];
    let mut n = 0;
    while let Some((v, visited)) = todo.pop() {
        // How far one shifts
        let far = !visited && !local(block, v) && todo.last().is_some_and(|&(x, done)| done && matches!(f.node(x).op, Op::Bin { op: BinOp::Shl | BinOp::Shr, b, .. } if b == v));
        if n == code.len() || f.ty(v) != if far { Ty::U64 } else { lane } { return None }
        if far && !matches!(f.node(v).op, Op::Const(k) if k < lane.bits() as u64) { return None }
        let mut input = |x, scalar| {
            let item = Some((x, scalar));
            let i = inputs.iter().position(|&p| p == item).or_else(|| inputs.iter().position(Option::is_none))?;
            inputs[i] = item;
            Some(if scalar { [ScalarB, ScalarC][i] } else { [B, C][i] })
        };
        code[n] = if v == c.index {
            if inputs[1].is_some_and(|p| p != (v, true)) { return None }
            inputs[1] = Some((v, true));
            Index
        } else if !local(block, v) {
            input(v, true)?
        } else {
            match f.node(v).op {
                Op::Load { addr, off } => {
                    let src = base(addr, lane)?;
                    if src != *first.get_or_insert(src) {
                        if off != 0 { return None }
                        input(src, false)?
                    } else if off == 0 { A }
                    else if off == lane.size() as i32 { Next }
                    else if off == 2 * lane.size() as i32 { Skip }
                    else { return None }
                }
                Op::Bin { op, a, b, trap: false, .. } => {
                    if !visited {
                        todo.extend([(v, true), (b, false), (a, false)]);
                        continue
                    }
                    match op {
                        BinOp::Add => Add, BinOp::Sub => Sub, BinOp::Mul => Mul, BinOp::Div => Div,
                        BinOp::And => And, BinOp::Or => Or, BinOp::Xor => Xor, BinOp::Shl => Shl, BinOp::Shr => Shr, _ => return None,
                    }
                }
                _ => return None,
            }
        };
        n += 1;
    }
    let e = Expr(code);
    let [other, right] = inputs.map(|p| p.map(|(v, _)| v));
    if !e.valid(lane, store.is_some(), other.map(|v| f.ty(v)), right.map(|v| f.ty(v))) { return None }
    let kind = if store.is_some() { Packet::Copy } else { Packet::Sum };
    Some(Plan { expr: Some(e), kind, lane, base: first?, other, right, runs: false })
}

fn plan(f: &Func, b: &Block, c: &Count) -> Option<Plan> {
    use Packet::*;
    let mut store = None;
    for &v in &b.nodes {
        let op = f.node(v).op;
        match op {
            Op::Param if c.zip.as_ref().is_some_and(|z| z.index == v) => {}
            Op::Store { addr, off: 0, a } if store.is_none() => store = Some((addr, a)),
            Op::Bounds { .. } if covered(b, c, op).is_some() => {}
            Op::Load { .. } | Op::Cast(_) | Op::Cmp { .. } | Op::Select { .. } => {}
            Op::Bin { trap: false, .. } if !op.has_effect(f.ty(v)) => {}
            _ => return None,
        }
    }
    let is_index = |x| x == c.index || c.zip.as_ref().is_some_and(|z| z.index == x);
    let base = |addr: Value, lane: Ty| {
        let Op::Bin { op: BinOp::Add, a, b: offset, trap: false, .. } = f.node(addr).op else { return None };
        let (a, offset) = if local(b, a) { (offset, a) } else { (a, offset) };
        if local(b, a) { return None }
        if lane.size() == 1 { return is_index(offset).then_some(a) }
        let Op::Bin { op: BinOp::Shl, a: i, b: shift, trap: false, .. } = f.node(offset).op else { return None };
        (is_index(i) && f.node(shift).op == Op::Const(lane.size().ilog2() as u64)).then_some(a)
    };
    if let Some(p) = expression(f, b, c, store, base) { return Some(p) }
    let source = |x| {
        // The same byte with or without a sign.
        let x = match f.node(x).op { Op::Cast(y) if f.ty(x).is_int() && f.ty(y).is_int() && f.ty(x).bits() == 8 && f.ty(y).bits() == 8 => y, _ => x };
        let Op::Load { addr, off: 0 } = f.node(x).op else { return None };
        base(addr, f.ty(x))
    };
    if let Some((addr, x)) = store {
        if b.params.len() != 1 { return None }
        let lane = f.ty(x);
        if lane.bits() < 32 { return None }
        let (kind, other) = if local(b, x) { (Copy, source(x)?) } else { (Fill, x) };
        return Some(Plan { expr: None, kind, lane, base: base(addr, lane)?, other: Some(other), right: None, runs: false })
    }
    if b.params.len() != 2 { return None }
    let acc = b.params[1 - c.slot];
    let out = f.ty(acc);
    if !out.is_int() || out.bits() < 32 { return None }
    let other = |a, b| if a == acc { Some(b) } else if b == acc { Some(a) } else { None };
    let count = |cond| {
        let Op::Cmp { op, a, b: rhs } = f.node(cond).op else { return None };
        let ty = f.ty(a);
        if !(ty.is_int() && matches!(ty.bits(), 8 | 32 | 64)) { return None }
        if !local(b, rhs) { Some((Count(op), a, Some(rhs))) }
        else if !local(b, a) {
            use CmpOp::*;
            Some((Count(match op { Lt => Gt, Gt => Lt, Le => Ge, Ge => Le, _ => op }), rhs, Some(a)))
        } else { None }
    };
    let (kind, x, scalar) = match f.node(c.next[1 - c.slot]).op {
        Op::Bin { op: BinOp::Add, a, b: rhs, trap: false, .. } => {
            let x = other(a, rhs)?;
            match f.node(x).op {
                Op::Cast(y) if pon_ssa::widens(f.ty(y), out) => (Sum, y, None),
                Op::Cast(y) if f.ty(y) == Ty::Bool => count(y)?,
                _ => (Sum, x, None),
            }
        }
        Op::Select { cond, a, b } if b == acc && matches!(f.node(a).op,
            Op::Bin { op: BinOp::Add, a, b, trap: false, .. } if other(a, b).is_some_and(|v| f.node(v).op == Op::Const(1))) => count(cond)?,
        Op::Select { cond, a, b } if out.bits() == 32 => {
            let x = other(a, b)?;
            let Op::Cmp { op: CmpOp::Lt | CmpOp::Le, a: l, b: r } = f.node(cond).op else { return None };
            if other(l, r)? != x { return None }
            (if a == l { Min } else { Max }, x, None)
        }
        _ => return None,
    };
    let lane = f.ty(x);
    let runs = if kind == Sum { pon_ssa::widens(lane, out) && pon_ssa::packets(lane) == 4 } else { matches!(kind, Count(_)) && lane.size() == 1 };
    Some(Plan { expr: None, kind, lane, base: source(x)?, other: scalar, right: None, runs })
}

impl Plan {
    // Widen several packets into the same pair of sums before moving the
    // result back to an integer register. Leave short loops scalar.
    fn width(&self, f: &Func, b: &Block, c: &Count, pairs: bool) -> usize {
        // Preserve the eight-turn threshold of scalar unrolling for sums.
        // Stores can process more lanes without horizontal reduction.
        let lanes = 16 / self.lane.size() as usize;
        // Two packets in each turn, unless there is hardly more than that to do.
        let two = if matches!(f.node(c.end).op, Op::Const(n) if n <= 4 * lanes as u64) { lanes } else { (2 * lanes).min(16) };
        if let Some(e) = self.expr {
            if !self.kind.stores() { return 8 }
            // Larger maps amortize setup.
            return if e.0[3] == pon_ssa::Lane::End { two } else { (4 * lanes).min(16) }
        }
        if self.kind == Packet::Sum && self.lane == Ty::U32 && f.ty(b.params[1 - c.slot]).bits() == 64 { 8 * lanes }
        else if pairs && matches!(self.kind, Packet::Count(_)) && self.lane.bits() == 32 { two } else { lanes }
    }

    /// The places that are read, other than the one that is written
    fn sources(&self) -> impl Iterator<Item = Value> {
        let (base, e) = (self.base, self.expr);
        [(pon_ssa::Lane::B, self.other), (pon_ssa::Lane::C, self.right)].into_iter().filter(move |(token, _)| e.is_none_or(|e| e.0.contains(token))).filter_map(|s| s.1).filter(move |&s| s != base)
    }
    fn overlaps(&self) -> bool { self.kind == Packet::Copy && self.sources().next().is_some() }
    fn guard(&self, g: &mut Build, mut cond: Option<Value>) -> Option<Value> {
        // Only a write reaching a later read in this group can change the
        // result. Unsigned subtraction also accepts a destination below the source.
        if self.kind == Packet::Copy {
            let bytes = g.constant(16);
            for src in self.sources() {
                let delta = g.bin(BinOp::Sub, self.base, src);
                let ok = g.put(Ty::Bool, Op::Cmp { op: CmpOp::Ge, a: delta, b: bytes });
                cond = Some(if let Some(cond) = cond { g.bin(BinOp::And, cond, ok) } else { ok });
            }
        }
        cond
    }

    /// A leading group of eight starts at a constant index and keeps short
    /// sums cheap. Run groups of sixteen, then at most one more eight.
    /// Each guard leaves at least one turn for the original scalar loop.
    fn indexed_sum(&self, g: &mut Build, b: &Block, c: &Count, end: Value, tail: impl Fn(Vec<Value>) -> Edge) {
        let start = g.at as u32;
        let edge = |n, args| Edge { to: BlockId(start + n), args };
        let params = |g: &mut Build| b.params.iter().map(|&v| g.put(g.f.ty(v), Op::Param)).collect::<Vec<_>>();
        let eight = g.constant(8);
        let sixteen = g.constant(16);
        let cond = g.lt(eight, end);
        g.f.blocks[g.at].term = Term::Branch { cond, then: edge(1, vec![]), els: tail(c.initial.clone()) };

        g.at += 1;
        let mut first = self.emit(g, c, c.initial.clone(), 8);
        first[c.slot] = eight;
        let cond = g.lt(sixteen, end);
        g.f.blocks[g.at].term = Term::Branch { cond, then: edge(2, vec![]), els: tail(first.clone()) };

        g.at += 1;
        let stop = g.bin(BinOp::Sub, end, sixteen);
        let cond = g.lt(eight, stop);
        g.f.blocks[g.at].term = Term::Branch { cond, then: edge(3, first.clone()), els: edge(5, first) };

        g.at += 1;
        let args = params(g);
        let mut full = self.emit(g, c, args, 16);
        let next = g.bin(BinOp::Add, full[c.slot], sixteen);
        full[c.slot] = next;
        let cond = g.lt(next, stop);
        g.f.blocks[g.at].term = Term::Branch { cond, then: edge(3, full.clone()), els: edge(4, vec![]) };

        g.at += 1;
        let left = g.bin(BinOp::Sub, end, next);
        let cond = g.lt(eight, left);
        g.f.blocks[g.at].term = Term::Branch { cond, then: edge(5, full.clone()), els: tail(full) };

        g.at += 1;
        let args = params(g);
        let mut last = self.emit(g, c, args, 8);
        last[c.slot] = g.bin(BinOp::Add, last[c.slot], eight);
        g.f.blocks[g.at].term = Term::Jump(tail(last));
    }

    /// 64 bytes in each turn: what they are compared with is made a vector once for all of them, and one sum is moved
    /// back to an integer register. Then 16 in each turn, and at least one turn for the loop of the source.
    fn in_runs(&self, g: &mut Build, b: &Block, c: &Count, end: Value, start: u64, tail: impl Fn(Vec<Value>) -> Edge) {
        let first = g.at as u32;
        let edge = |n, args| Edge { to: BlockId(first + n), args };
        let params = |g: &mut Build| b.params.iter().map(|&v| g.put(g.f.ty(v), Op::Param)).collect::<Vec<_>>();
        let enough = |g: &mut Build, left: Value, n: u64| { let least = g.constant(n); g.put(Ty::Bool, Op::Cmp { op: CmpOp::Ge, a: left, b: least }) };
        // The turns of `width` bytes, in the form that `pon_emit` expects.
        let turns = |g: &mut Build, n: u32, stop: Value, width: usize, after: &dyn Fn(Vec<Value>) -> Edge| {
            g.at += 1;
            let args = params(g);
            let i = args[c.slot];
            let mut args = self.emit(g, c, args, width);
            let step = g.constant(width as u64);
            args[c.slot] = g.bin(BinOp::Add, i, step);
            let cond = g.lt(args[c.slot], stop);
            g.f.blocks[g.at].term = Term::Branch { cond, then: edge(n, args.clone()), els: after(args) };
        };
        let lanes = 16 / self.lane.size() as u64;
        // Most texts are short: they take one step to the loop of the source.
        let cond = enough(g, end, start + lanes + 1);
        g.f.blocks[g.at].term = Term::Branch { cond, then: edge(1, vec![]), els: tail(c.initial.clone()) };
        g.at += 1;
        let cond = enough(g, end, start + 4 * lanes + 1);
        let stops = [4 * lanes, lanes].map(|n| { let step = g.constant(n); g.bin(BinOp::Sub, end, step) });
        g.f.blocks[g.at].term = Term::Branch { cond, then: edge(2, c.initial.clone()), els: edge(4, c.initial.clone()) };
        turns(g, 2, stops[0], 4 * lanes as usize, &|args| edge(3, args));

        g.at += 1;
        let args = params(g);
        let left = g.bin(BinOp::Sub, end, args[c.slot]);
        let cond = enough(g, left, lanes + 1);
        g.f.blocks[g.at].term = Term::Branch { cond, then: edge(4, args.clone()), els: tail(args) };
        turns(g, 4, stops[1], lanes as usize, &|args| tail(args));
    }

    fn emit(&self, g: &mut Build, c: &Count, mut args: Vec<Value>, width: usize) -> Vec<Value> {
        let i = args[c.slot];
        let size = g.constant(self.lane.size() as u64);
        let zero = i == c.initial[c.slot];
        let offset = if zero { i } else { g.bin(BinOp::Mul, i, size) };
        let a = if zero { self.base } else { g.bin(BinOp::Add, self.base, offset) };
        if let Some(e) = self.expr {
            let mut arg = |v, token| if e.0.contains(&token) { g.bin(BinOp::Add, v, offset) } else if v == c.index { i } else { v };
            let b = self.other.map(|v| arg(v, pon_ssa::Lane::B));
            let c_arg = self.right.map(|v| arg(v, pon_ssa::Lane::C));
            let ty = if self.kind.stores() { Ty::Unit } else { self.lane };
            let v = g.put(ty, Op::Vector { bytes: width as u8 * self.lane.size() as u8, e, store: self.kind.stores(), lane: self.lane, a, b: b.unwrap_or(a), c: c_arg.unwrap_or(a) });
            if !self.kind.stores() {
                let j = 1 - c.slot;
                args[j] = g.bin(BinOp::Add, args[j], v);
            }
            return args
        }
        let b = match self.kind {
            Packet::Copy => Some(g.bin(BinOp::Add, self.other.unwrap(), offset)),
            _ => self.other,
        };
        let ty = if self.kind.stores() { Ty::Unit } else { g.f.ty(args[1 - c.slot]) };
        let mut v = g.put(ty, Op::Packet { kind: self.kind, lane: self.lane, a, b });
        for k in 1..width * self.lane.size() as usize / 16 {
            let off = g.constant((16 * k) as u64);
            let addr = g.bin(BinOp::Add, a, off);
            let part = g.put(ty, Op::Packet { kind: self.kind, lane: self.lane, a: addr, b });
            v = g.bin(BinOp::Add, v, part);
        }
        if !self.kind.stores() {
            let acc = args[1 - c.slot];
            args[1 - c.slot] = if matches!(self.kind, Packet::Min | Packet::Max) {
                let cond = g.lt(v, acc);
                let (a, b) = if self.kind == Packet::Min { (v, acc) } else { (acc, v) };
                g.put(ty, Op::Select { cond, a, b })
            } else { g.bin(BinOp::Add, acc, v) };
        }
        args
    }
}

// A slice iterator can consume min(step, remaining) instead of advancing
// one index. Run groups of complete chunks with constant strides, then
// return to the original header for the tail (including a partial chunk).
fn chunks(f: &mut Func, h: usize, preds: &Preds, budget: &mut usize) -> Option<()> {
    const WIDTH: usize = 4;
    let header = &f.blocks[h];
    let Term::Branch { cond, els, .. } = &header.term else { return None };
    let Op::Cmp { op: CmpOp::Eq, a: left, b: zero } = f.node(*cond).op else { return None };
    if f.ty(left) != Ty::Usize || f.node(zero).op != Op::Const(0) || header.nodes != [*cond] { return None }
    let slot = header.params.iter().position(|&x| x == left)?;
    let test = els.to.0 as usize;
    let check = &f.blocks[test];
    if test <= h || preds.of(test).len() != 1 || !check.params.is_empty() { return None }
    let Term::Branch { cond, then, .. } = &check.term else { return None };
    let Op::Cmp { op: CmpOp::Le, a: take, b } = f.node(*cond).op else { return None };
    let Op::Select { cond: full, a: step, b: rest } = f.node(take).op else { return None };
    if b != left || rest != left || check.nodes != [full, take, *cond] { return None }
    let Op::Cmp { op: CmpOp::Ge, a, b: limit } = f.node(full).op else { return None };
    let Op::Const(n) = f.node(step).op else { return None };
    let group = n.checked_mul(WIDTH as u64)?.checked_add(1)?;
    if a != left || n == 0 || f.node(limit).op != Op::Const(n + 1) { return None }
    let k = then.to.0 as usize;
    let body = &f.blocks[k];
    if k <= test || preds.of(k).len() != 1 || !body.params.is_empty() || preds.of(h).len() != 2 { return None }
    let Term::Jump(back) = &body.term else { return None };
    if back.to.0 as usize != h { return None }
    let Op::Bin { op: BinOp::Sub, a, b, trap: false, loc } = f.node(back.args[slot]).op else { return None };
    if a != left || b != take || body.nodes.len() > 16 { return None }
    let cost = WIDTH * body.nodes.len() + 8;
    if cost > *budget || !body.nodes.iter().any(|&v| matches!(f.node(v).op, Op::Load { .. })) { return None }
    if !body.nodes.iter().all(|&v| matches!(f.node(v).op, Op::Load { .. } | Op::Bin { trap: false, .. } | Op::Cmp { .. } | Op::Select { .. })
        && !f.node(v).op.has_effect(f.ty(v))) { return None }
    let entry = *preds.of(h).iter().find(|&&e| e as usize / 2 != k)?;
    let initial = edge(f, entry).args.clone();
    let (params, nodes, next) = (header.params.clone(), body.nodes.clone(), back.args.clone());
    *budget -= cost;
    let guard = f.blocks.len();
    let run = BlockId(guard as u32 + 1);
    let tail = BlockId(h as u32);
    let e = edges_mut(&mut f.blocks[entry as usize / 2].term).nth(entry as usize % 2).unwrap();
    e.to = BlockId(guard as u32);
    e.args.clear();
    for _ in 0..2 { f.blocks.push(Block { params: vec![], nodes: vec![], term: Term::Unreachable, loop_depth: 0 }) }
    let mut g = Build { f, at: guard, loc };
    let least = g.constant(group);
    let cond = g.lt(initial[slot], least);
    g.f.blocks[guard].term = Term::Branch { cond, then: Edge { to: tail, args: initial.clone() }, els: Edge { to: run, args: initial } };
    let yes = g.put(Ty::Bool, Op::Const(1));
    let no = g.put(Ty::Bool, Op::Const(0));
    g.at += 1;
    let mut args: Vec<_> = params.iter().map(|&v| g.put(g.f.ty(v), Op::Param)).collect();
    for _ in 0..WIDTH {
        let mut map: Vec<_> = params.iter().copied().zip(args).collect();
        map.extend([(take, step), (full, yes), (g.f.blocks[test].nodes[2], yes), (g.f.blocks[h].nodes[0], no)]);
        let get = |m: &[(Value, Value)], x| m.iter().find(|p| p.0 == x).map_or(x, |p| p.1);
        for &v in &nodes {
            let Node { ty, mut op } = *g.f.node(v);
            map_operands(&mut op, &mut [], |x| get(&map, x));
            map.push((v, g.put(ty, op)));
        }
        args = next.iter().map(|&v| get(&map, v)).collect();
    }
    let cond = g.lt(args[slot], least);
    g.f.blocks[g.at].term = Term::Branch { cond, then: Edge { to: tail, args: args.clone() }, els: Edge { to: run, args } };
    Some(())
}

/// Version a small counted loop over rows. The slow path retains every
/// check, in order with the original effects. No loads or stores move.
pub fn rows(f: &mut Func) -> bool {
    let mut preds = None;
    // At most one copy per function, up to 32 nodes and four blocks.
    for latch in 1..f.blocks.len() {
        let Term::Branch { cond, then, .. } = &f.blocks[latch].term else { continue };
        let h = then.to.0 as usize;
        if h == 0 || h > latch || latch - h > 3 { continue }
        let Op::Cmp { op: CmpOp::Lt, a: step, b: end } = f.node(*cond).op else { continue };
        let Op::Bin { op: BinOp::Add, a: i, b: one, trap: false, loc } = f.node(step).op else { continue };
        if f.ty(i) != Ty::Usize || f.node(one).op != Op::Const(1) { continue }
        let Some(slot) = f.blocks[h].params.iter().position(|&v| v == i) else { continue };
        let body = &f.blocks[h..=latch];
        if then.args[slot] != step || !body.iter().any(|b| b.nodes.iter().any(|&v| matches!(f.node(v).op, Op::Bounds { .. }))) { continue }
        let cost = body.iter().map(|b| b.nodes.len() + b.params.len()).sum::<usize>();
        if cost > 32 { continue }
        let outside = |v| !body.iter().any(|b| local(b, v));
        if !outside(end) || !outside(one) { continue }
        let mut checks = vec![];
        for &v in body.iter().flat_map(|b| &b.nodes) {
            let Op::Bounds { index, len, .. } = f.node(v).op else { continue };
            let Op::Bin { op: BinOp::Add, a, b, .. } = f.node(index).op else { continue };
            let base = if a == i { b } else if b == i { a } else { continue };
            if outside(base) && outside(len) { checks.push((v, base, len)) }
        }
        if checks.is_empty() || checks.len() > 3 { continue }
        let preds = preds.get_or_insert_with(|| Preds::new(f));
        let &[entry, back] = preds.of(h) else { continue };
        if entry as usize / 2 >= h || back as usize != latch * 2 || f.node(edge(f, entry).args[slot]).op != Op::Const(0) { continue }
        // A single entry, with only forward edges inside. In particular
        // every external operand is already defined on the incoming edge.
        if (h + 1..=latch).any(|b| preds.of(b).iter().any(|&e| !(h..b).contains(&(e as usize / 2)))) { continue }
        let mut twin = vec![Value(NONE); f.nodes.len()];
        let blocks: Vec<_> = (h as u32..=latch as u32).collect();
        let fast = f.blocks.len();
        crate::peel::copy(f, &[], h as u32, &blocks, &mut twin);
        let Term::Branch { then, .. } = &mut f.blocks[fast + latch - h].term else { unreachable!() };
        then.to = BlockId(fast as u32);
        let guard = f.blocks.len();
        for b in &mut f.blocks[fast..guard] {
            b.nodes.retain(|&v| !checks.iter().any(|&(old, _, _)| twin[old.0 as usize] == v));
        }
        let edge = edges_mut(&mut f.blocks[entry as usize / 2].term).nth(entry as usize % 2).unwrap();
        let slow = std::mem::replace(edge, Edge { to: BlockId(guard as u32), args: vec![] });
        f.blocks.push(Block { params: vec![], nodes: vec![], term: Term::Unreachable, loop_depth: 0 });
        let mut g = Build { f, at: guard, loc };
        // end == 0 makes last == usize::MAX, so even a do-while loop
        // that executes once for zero takes the checked path.
        let last = g.bin(BinOp::Sub, end, one);
        let mut ok = None;
        for (_, base, len) in checks {
            let inside = g.lt(base, len);
            let room = g.bin(BinOp::Sub, len, base);
            let fits = g.lt(last, room);
            let both = g.bin(BinOp::And, inside, fits);
            ok = Some(if let Some(prev) = ok { g.bin(BinOp::And, prev, both) } else { both });
        }
        let then = Edge { to: BlockId(fast as u32), args: slow.args.clone() };
        g.f.blocks[guard].term = Term::Branch { cond: ok.unwrap(), then, els: slow };
        if h == latch { row_addresses(&mut g, fast, twin[i.0 as usize]); }
        reorder(f);
        let pairs = twin.into_iter().enumerate().filter(|(_, t)| t.0 != NONE).map(|(v, t)| (Value(v as u32), t)).collect::<Vec<_>>();
        crate::peel::repair(f, &pairs, false);
        return true
    }
    false
}

/// For a single-block row, expose base + i * stride to the existing packet
/// matcher. Reassociate only wrapping address calculations. The packet
/// guard then compares the adjusted addresses, including shifted aliases.
fn row_addresses(g: &mut Build, fast: usize, index: Value) {
    let b = &g.f.blocks[fast];
    let mut addresses = vec![];
    for &v in &b.nodes {
        let (addr, lane) = match g.f.node(v).op {
            Op::Load { addr, .. } => (addr, g.f.ty(v)),
            Op::Store { addr, a, .. } => (addr, g.f.ty(a)),
            _ => continue,
        };
        if !local(b, addr) || addresses.iter().any(|&(p, _, _, _)| p == addr) { continue }
        let Op::Bin { op: BinOp::Add, a, b: rhs, trap: false, .. } = g.f.node(addr).op else { continue };
        let (ptr, scaled) = if local(b, a) { (rhs, a) } else { (a, rhs) };
        if local(b, ptr) { continue }
        let (pos, shift) = if lane.size() == 1 { (scaled, None) } else {
            let Op::Bin { op: BinOp::Shl, a, b: by, trap: false, .. } = g.f.node(scaled).op else { continue };
            if local(b, by) || g.f.node(by).op != Op::Const(lane.size().ilog2() as u64) { continue }
            (a, Some(by))
        };
        let Op::Bin { op: BinOp::Add, a, b: rhs, trap: false, .. } = g.f.node(pos).op else { continue };
        let start = if a == index { rhs } else if rhs == index { a } else { continue };
        if !local(b, start) { addresses.push((addr, ptr, start, shift)) }
    }
    let guard = g.at;
    for (addr, ptr, start, shift) in addresses {
        let offset = shift.map_or(start, |by| g.bin(BinOp::Shl, start, by));
        let base = g.bin(BinOp::Add, ptr, offset);
        let delta = if let Some(by) = shift {
            g.at = fast;
            let v = g.bin(BinOp::Shl, index, by);
            g.f.blocks[fast].nodes.rotate_right(1);
            g.at = guard;
            v
        } else { index };
        g.f.nodes[addr.0 as usize].op = Op::Bin { op: BinOp::Add, a: base, b: delta, trap: false, loc: g.loc };
    }
}
