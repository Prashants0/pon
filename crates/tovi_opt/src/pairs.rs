//! The same operation on two or four floating-point numbers at once, where a program does it to each of them: the
//! `x`, `y` and `z` of a vector, the elements of a matrix.
//!
//! It begins at stores to places next to each other, at the terms of a sum and at the vectors that `sums` has put together,
//! and goes from there to the operands. Where
//! these are not made by the same operation, they are put side by side (`Op::Join`), and where one number is needed alone,
//! it is taken out (`Op::Half`); a tree is used only if it saves clearly more than that takes. Every number is computed by
//! the operations of the program in their order, so all results are the same to the bit,
//! except for the bits of a NaN, which Rust leaves open.
//!
//! A *part* is a piece of a block without calls and other operations that all the rest has to wait for. Vectors are made
//! and used in one part.
use crate::cfg::*;
use crate::mem::{self, Base, Checked, Index, Lent, Place, Slots, Write};
use tovi_ir::{BinOp, FloatOp, Ty};
use tovi_ssa::{Func, Node, Op, Value};

/// What a tree has to save, where an addition is 2.
const ENOUGH: i32 = 3;
/// So many trees that save less are tried together.
const TOGETHER: usize = 8;
const DEPTH: u32 = 16;
/// So many nodes between the first root or quotient and the last one are too far for the processor to see both at once, and
/// so many of them are too many to keep the results (on ARM64 twice as many).
const APART: usize = 100;
const MOST: usize = 16;
/// The largest part in nodes, and in nodes that touch memory.
const PART: usize = 3000;
const MEMORY: usize = 400;
/// Steps for all trees of a function.
const BUDGET: i64 = 200_000;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// The operation of the lanes.
    Do,
    Load,
    Store,
    /// Two groups or, if `kids` is empty, two single values side by side.
    Join,
    /// Constants, which are read from a table.
    Table,
    /// Half of a group of four.
    Low, High,
    /// Instead of a vector that the block puts together already: the node `other`.
    Given,
}

#[derive(Clone, Copy, Debug)]
struct Group { kind: Kind, n: usize, lanes: [Value; 4], /** Bits of the lanes that are done here and not elsewhere too */ own: u8, kids: [u32; 2], /** For `join_of`, or what is `Given` */ other: u32, /** A lane that is multiplied by 1, here or in what this is put together from, may have other bits, so only arithmetic may use it */ loose: bool }
impl Group {
    fn lanes(&self) -> &[Value] { &self.lanes[..self.n] }
    /// The lanes for which no single operation is left, with their numbers. `Do`: at least one.
    fn mine(&self) -> impl Iterator<Item = (usize, Value)> + use<> { let g = *self; (0..g.n).filter(move |i| g.own >> i & 1 != 0).map(move |i| (i, g.lanes[i])) }
    /// One of them
    fn one(&self) -> Value { self.lanes[self.own.trailing_zeros() as usize % 4] }
    /// Do its lanes belong to it, so that no single operations are left for them?
    fn owns(&self) -> bool { matches!(self.kind, Kind::Do | Kind::Load | Kind::Store) }
}

#[derive(Clone, Copy)]
struct Part { block: usize, from: usize, to: usize }

struct Plan<'a> {
    f: &'a Func,
    slots: Slots,
    x64: bool,
    /// The nodes of all blocks, and where each of them stands there.
    all: Vec<Value>,
    pos: Vec<u32>,
    places: Vec<Place>,
    place_of: Vec<u32>,
    parts: Vec<Part>,
    /// The block of each value, and how many loops each block is in.
    block_of: Vec<u32>,
    depth: Vec<u32>,
    loops: Option<Loops>,
    /// Copies, with what they write to.
    copies: Vec<(Value, Place)>,
    /// All stores, with their part.
    stores: Vec<(Value, u32)>,
    /// The value that each one is added to.
    added_to: Vec<Value>,
    /// How often each value is needed alone.
    need: Vec<i32>,
    groups: Vec<Group>,
    group_of: Vec<u32>,
    /// The last `Join` that begins with each value. The one before is its `other`.
    join_of: Vec<u32>,
    /// The part in work, and its first group.
    now: usize,
    first: usize,
    /// Its nodes that touch memory or may panic.
    touching: Vec<Value>,
    touch_of: Vec<u32>,
    /// Stores that could be made at once are expected to be.
    hopeful: bool,
    /// The first ones of loads that turned out to be better alone.
    apart: Vec<Value>,
    /// How many operations of its part each value waits for, one behind the other.
    level: Vec<u32>,
    /// What the groups of the part save.
    total: i32,
    /// Loads that all lanes need as often elsewhere are taken to be of use there.
    generous: bool,
    trees: i32,
    /// Each tree is tried in the order at once.
    careful: bool,
    /// Roots and quotients stand first, with what they need.
    early: bool,
    budget: i64,
    /// The lanes of the trees that were not worth it alone
    refused: Vec<Vec<Value>>,
    /// The constant 1 as F32
    unit: Value,
    /// Is what is built now for arithmetic only?
    within: bool,
    mark: Vec<u32>,
    epoch: u32,
}

fn arithmetic(n: &Node) -> bool {
    matches!(n.ty, Ty::F32 | Ty::F64) && matches!(n.op, Op::Bin { op: BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div, .. } | Op::Neg { .. } | Op::Float { op: FloatOp::Sqrt, .. })
}
/// Is this never a signalling NaN? A multiplication by 1 would turn that into a quiet one, but what a program only moves keeps
/// its bits.
fn quiet(f: &Func, v: Value) -> bool {
    match f.node(v).op {
        Op::Bin { .. } | Op::Float { op: FloatOp::Sqrt, .. } => true,
        Op::Cast(a) => f.ty(a) != Ty::F32,
        Op::Const(bits) => !f32::from_bits(bits as u32).is_nan(),
        _ => false,
    }
}
/// Does the processor take long for this, while it could do many other things?
fn slow(n: &Node) -> bool { arithmetic(n) && matches!(n.op, Op::Bin { op: BinOp::Div, .. } | Op::Float { .. }) }
/// Is this a computation that may stand between the operations of a vector?
fn simple(n: &Node) -> bool {
    match n.op {
        Op::Bin { op, .. } => op != BinOp::Rem || !n.ty.is_float(),
        Op::Float { op, .. } => matches!(op, FloatOp::Sqrt | FloatOp::Abs),
        Op::Const(_) | Op::SlotAddr(_) | Op::StrAddr(_) | Op::TableAddr(_) | Op::FnAddr(_) | Op::Cmp { .. } | Op::Not(_) | Op::Neg { .. } | Op::Cast(_) | Op::Bits(_)
        | Op::Select { .. } | Op::MulHi { .. } | Op::DivUnchecked { .. } | Op::RemUnchecked { .. } | Op::Bit { .. } | Op::Rotate { .. }
        | Op::Load { .. } | Op::Store { .. } | Op::Bounds { .. } | Op::Join { .. } | Op::Half { .. } => true,
        _ => false,
    }
}
fn panics(n: &Node) -> bool {
    match n.op {
        Op::Bounds { .. } => true,
        Op::Bin { op: BinOp::Div | BinOp::Rem, .. } => !n.ty.is_float(),
        Op::Bin { trap, .. } | Op::Neg { trap, .. } => trap && !n.ty.is_float(),
        _ => false,
    }
}

pub fn pairs(f: &mut Func, lent: &[Lent], x64: bool) -> bool {
    if !f.blocks.iter().any(|b| b.nodes.iter().filter(|v| arithmetic(f.node(**v))).nth(1).is_some()) { return false }
    // Only F32 comes in fours.
    let unit = f.blocks.iter().any(|b| b.nodes.iter().filter(|v| { let n = f.node(**v); n.ty == Ty::F32 && matches!(n.op, Op::Bin { op: BinOp::Mul, .. }) }).nth(3).is_some());
    if unit {
        f.nodes.push(Node { op: Op::Const(1f32.to_bits() as u64), ty: Ty::F32 });
        let v = Value(f.nodes.len() as u32 - 1);
        f.blocks[0].nodes.insert(0, v);
    }
    let done = make(f, lent, x64, unit);
    if unit && !done {
        f.blocks[0].nodes.remove(0);
        f.nodes.pop();
    }
    done
}
fn make(f: &mut Func, lent: &[Lent], x64: bool, unit: bool) -> bool {
    let mut p = Plan::new(f, lent, x64);
    if unit { p.unit = Value(p.f.nodes.len() as u32 - 1) }
    let mut orders: Vec<_> = (0..p.parts.len()).map(|i| p.part(i)).collect();
    // Were all the stores made at once that the loads rely on? If not, those loads stay single.
    for round in 0..4 {
        p.hopeful = false;
        let mut again = vec![];
        for i in 0..orders.len() {
            let Some((from, to, _)) = orders[i] else { continue };
            let known = p.apart.len();
            for g in from..to { let g = p.groups[g]; if g.kind == Kind::Load && p.halting(g.lanes()) { p.apart.push(g.lanes[0]) } }
            if p.apart.len() > known { again.push(i) }
        }
        if again.is_empty() { break }
        p.hopeful = round < 2;
        for i in again {
            let (from, to, _) = orders[i].take().unwrap();
            orders[i] = p.mended(i, from, to);
            if orders[i].is_none() && round < 3 { orders[i] = p.part(i) }
        }
    }
    let orders: Vec<_> = orders.into_iter().enumerate().filter_map(|(i, o)| Some((p.parts[i], o?.2))).collect();
    if orders.is_empty() { return false }
    let Plan { groups, group_of, need, .. } = p;
    write(f, orders, &groups, &group_of, &need);
    crate::clean::dead(f);
    true
}

impl<'a> Plan<'a> {
    fn new(f: &'a Func, lent: &[Lent], x64: bool) -> Self {
        let n = f.nodes.len();
        let mut p = Plan {
            f, slots: Slots::all(f, lent), x64, all: vec![], pos: vec![NONE; n], places: vec![], place_of: vec![NONE; n], parts: vec![], block_of: vec![NONE; n], depth: vec![], loops: None, copies: vec![], stores: vec![], added_to: if x64 { vec![] } else { vec![Value(NONE); n] },
            need: vec![0; n], groups: vec![], group_of: vec![NONE; n], join_of: vec![NONE; n], now: 0, first: 0, touching: vec![],
            touch_of: vec![NONE; n], hopeful: true, apart: vec![], level: vec![0; n], total: 0, generous: false, trees: 0, careful: false, early: false, budget: BUDGET, refused: vec![], within: false, unit: Value(NONE), mark: vec![0; n], epoch: 0,
        };
        for (b, bl) in f.blocks.iter().enumerate() {
            let mut checked = Checked::default();
            let mut from = p.all.len();
            for &v in &bl.params { p.block_of[v.0 as usize] = b as u32 }
            for (i, &v) in bl.nodes.iter().enumerate() {
                let node = f.node(v);
                node.op.operands(&f.pool, |u| p.need[u.0 as usize] += 1);
                let mut level = 0;
                node.op.operands(&f.pool, |u| if p.pos[u.0 as usize] != NONE && p.pos[u.0 as usize] >= from as u32 { level = level.max(p.level[u.0 as usize] + 1) });
                p.level[v.0 as usize] = level;
                p.pos[v.0 as usize] = p.all.len() as u32;
                p.block_of[v.0 as usize] = b as u32;
                p.all.push(v);
                let here = p.all.len();
                match node.op {
                    Op::Load { addr, off } => p.touch(v, addr, off, node.ty, &checked),
                    Op::Store { addr, off, a } => { p.touch(v, addr, off, f.ty(a), &checked); p.stores.push((v, p.parts.len() as u32)) }
                    Op::Copy { to, size, .. } => p.copies.push((v, mem::place(f, &p.slots, to, 0, size as u64, |_| None))),
                    Op::Bin { op: BinOp::Add, a, b, .. } if !x64 && arithmetic(node) => (p.added_to[a.0 as usize], p.added_to[b.0 as usize]) = (b, a),
                    _ => checked.pass(f, &node.op),
                }
                if !simple(node) { p.parts.push(Part { block: b, from, to: here - 1 }); from = here }
                else if i + 1 == bl.nodes.len() { p.parts.push(Part { block: b, from, to: here }) }
            }
            for_term(&bl.term, |u| p.need[u.0 as usize] += 1);
        }
        let blocks = f.blocks.len();
        p.depth = vec![0; blocks];
        if blocks > 1 {
            let preds = Preds::new(f);
            let loops = Loops::new(blocks, &preds, &Dom::new(blocks, &preds));
            for b in 0..blocks { if loops.of[b] != NONE { p.depth[b] = loops.depth[loops.of[b] as usize] } }
            p.loops = Some(loops);
        }
        p
    }
    fn touch(&mut self, v: Value, addr: Value, off: i32, ty: Ty, checked: &Checked) {
        self.place_of[v.0 as usize] = self.places.len() as u32;
        self.places.push(mem::place(self.f, &self.slots, addr, off as i64, ty.size() as u64, |v| checked.range(self.f, v)).of_type(ty));
    }
    fn place(&self, v: Value) -> &Place { &self.places[self.place_of[v.0 as usize] as usize] }
    fn here(&self, v: Value) -> bool { let p = self.parts[self.now]; (p.from..p.to).contains(&(self.pos[v.0 as usize] as usize)) }
    fn group(&self, v: Value) -> u32 { self.group_of[v.0 as usize] }
    /// Is `b` in memory right behind `a`?
    fn next(&self, a: Value, b: Value) -> bool {
        let (p, q) = (self.place(a), self.place(b));
        p.base == q.base && p.index == q.index && p.index != Index::Other && p.size == q.size && p.off.wrapping_add(p.size as i64) == q.off
    }

    /// Finds the trees of a part, and gives its groups and the new order of its nodes, where numbers from `f.nodes.len()` on are groups.
    fn part(&mut self, i: usize) -> Option<(usize, usize, Vec<u32>)> {
        let part = self.parts[i];
        (self.now, self.first) = (i, self.groups.len());
        let f = self.f;
        let nodes = self.all[part.from..part.to].to_vec();
        if nodes.len() > PART || nodes.iter().filter(|v| arithmetic(f.node(**v))).nth(1).is_none() { return None }
        self.touching(&nodes);
        if self.touching.len() > MEMORY { return None }
        // What one tree loads may serve the next one too: `generous` counts on it, and all have to be worth it in the end.
        // Seldom two trees wait for each other. Then they are tried one by one.
        for (generous, careful) in [(true, false), (false, false), (false, true)] {
            (self.generous, self.careful, self.trees, self.total) = (generous, careful, 0, 0);
            self.seeds(&nodes);
            self.generous = false;
            if self.trees == 0 { return None }
            match self.accepted(&nodes) { Some(Some(o)) => return Some((self.first, self.groups.len(), o)), Some(None) => { self.undo(self.first); return None } None => {} }
            self.undo(self.first);
        }
        None
    }
    /// The order with these groups, if they are worth it: nothing if others may be, and no order if there are too few registers.
    fn accepted(&mut self, nodes: &[Value]) -> Option<Option<Vec<u32>>> {
        let saves = self.saved();
        if saves < ENOUGH * self.trees { return None }
        let order = self.order()?;
        // Each load and store that this takes is in the way of about eight nodes.
        let mut crowded = self.crowded(&order) as i64;
        if crowded / 8 >= saves as i64 {
            // And without the groups?
            let (from, to) = (self.first, self.groups.len());
            self.forget(from, to);
            let plain: Vec<u32> = nodes.iter().map(|v| v.0).collect();
            crowded -= self.crowded(&plain) as i64;
            for g in from..to { self.apply(g as u32) }
        }
        if crowded / 8 >= saves as i64 { return Some(None) }
        Some(Some(self.sooner(&order).unwrap_or(order)))
    }
    /// The order with all roots and quotients in front, where they stand so far apart that the processor does not see the next
    /// one while it waits for the one before. Done at once, all of them take little more time than one.
    fn sooner(&mut self, order: &[u32]) -> Option<Vec<u32>> {
        let mut at = order.iter().enumerate().filter(|(_, x)| self.takes_long(**x)).map(|(i, _)| i);
        let first = at.next()?;
        let (last, more) = at.fold((first, 0), |(_, n), i| (i, n + 1));
        if last - first < APART || more >= if self.x64 { MOST } else { 2 * MOST } { return None }
        self.early = true;
        let new = self.order();
        self.early = false;
        let new = new?;
        // The numbers in between have to be somewhere, but even ten too many at every node take less time than the waiting.
        (self.crowded(&new) <= self.crowded(order) + 12 * order.len() as u32).then_some(new)
    }
    fn takes_long(&self, x: u32) -> bool {
        let g = (x as usize).checked_sub(self.f.nodes.len()).map(|g| &self.groups[g]);
        slow(self.f.node(match g { None => Value(x), Some(g) if g.kind == Kind::Do => g.one(), _ => return false }))
    }
    /// The same groups for a part without the loads that are to stay `apart`, if they are still worth it.
    fn mended(&mut self, i: usize, from: usize, to: usize) -> Option<(usize, usize, Vec<u32>)> {
        let part = self.parts[i];
        let nodes = self.all[part.from..part.to].to_vec();
        self.forget(from, to);
        (self.now, self.first) = (i, self.groups.len());
        // All groups of the part stand together.
        let moved = |k: u32| if k == NONE { NONE } else { k - from as u32 + self.first as u32 };
        let new: Vec<Group> = self.groups[from..to].iter().map(|g| Group { kids: g.kids.map(moved), ..*g }).collect();
        self.groups.extend(new);
        for g in self.first..self.groups.len() { self.apply(g as u32) }
        self.touching(&nodes);
        self.trees = 0;
        for g in self.first..self.groups.len() {
            let x = self.groups[g];
            if x.kind == Kind::Do || x.kind == Kind::Store { self.trees = self.trees.max(1) }
            if x.kind != Kind::Load || !self.apart.contains(&x.lanes[0]) { continue }
            for v in x.lanes() { self.group_of[v.0 as usize] = NONE }
            self.groups[g].kind = Kind::Join;
            self.apply(g as u32);
            if x.n == 4 { self.groups[g].kids = [self.build(&x.lanes[..2], 1), self.build(&x.lanes[2..], 1)] }
        }
        if let Some(Some(o)) = self.accepted(&nodes) { return Some((self.first, self.groups.len(), o)) }
        self.undo(self.first);
        None
    }
    fn seeds(&mut self, nodes: &[Value]) {
        let f = self.f;
        // Stores to places one after the other
        let stores: Vec<Value> = nodes.iter().copied().filter(|&v| matches!(f.node(v).op, Op::Store { a, .. } if f.ty(a).is_float())).collect();
        let follower: Vec<Option<usize>> = stores.iter().map(|&a| stores.iter().position(|&b| self.next(a, b))).collect();
        for i in 0..stores.len() {
            if follower.contains(&Some(i)) { continue }
            let mut run = vec![stores[i]];
            let mut at = i;
            while let Some(j) = follower[at] && run.len() < stores.len().min(64) { run.push(stores[j]); at = j }
            // Of a run of more than two, those together that fit best: the rows of a matrix, not the end of one and the
            // beginning of the next one
            let values: Vec<Value> = run.iter().map(|&v| self.stored(v)).collect();
            let fits: Vec<i32> = if run.len() > 2 { values.windows(2).map(|w| self.fit(w[0], w[1], 2)).collect() } else { vec![0] };
            let mut all = vec![];
            for n in [4, 2] {
                if n == 4 && self.place(run[0]).size != 4 { continue }
                for at in 0..(run.len() + 1).saturating_sub(n) {
                    // Four are better than two.
                    all.push((-fits[at..at + n - 1].iter().sum::<i32>(), at, n))
                }
            }
            all.sort_unstable();
            for (_, at, n) in all { self.tree(&run[at..at + n]); }
        }
        if !self.refused.is_empty() { self.together() }
        // The vectors that are there already, but not halves of others
        for (i, &v) in nodes.iter().enumerate() {
            if self.group(v) != NONE { continue }
            let Op::Join { a, b } = f.node(v).op else { continue };
            if nodes[i + 1..].iter().any(|&u| matches!(f.node(u).op, Op::Join { a, b } if a == v || b == v)) { continue }
            match (f.node(a).op, f.node(b).op) {
                _ if !f.ty(a).is_vector() => self.given(v, &[a, b]),
                (Op::Join { a: p, b: q }, Op::Join { a: r, b: s }) if self.here(a) && self.here(b) && self.need[a.0 as usize] == 1 && self.need[b.0 as usize] == 1 => self.given(v, &[p, q, r, s]),
                _ => {}
            }
        }
        // The terms of sums
        for &v in nodes.iter().rev() {
            let Op::Bin { op: BinOp::Add | BinOp::Sub, .. } = f.node(v).op else { continue };
            if !arithmetic(f.node(v)) || self.group(v) != NONE { continue }
            let mut terms = vec![];
            let mut at = v;
            while let Op::Bin { op: BinOp::Add | BinOp::Sub, a, b, .. } = f.node(at).op && self.here(at) && self.group(at) == NONE && terms.len() < 16 { terms.push(b); at = a }
            terms.push(at);
            terms.reverse();
            let mut i = 0;
            while i + 1 < terms.len() {
                let (a, b) = (terms[i], terms[i + 1]);
                let try_it = a != b && self.here(a) && self.here(b) && self.group(a) == NONE && self.group(b) == NONE && arithmetic(f.node(a)) && self.alike(a, b);
                i += if try_it && self.tree(&[a, b]) { 2 } else { 1 };
            }
        }
        self.left(nodes);
    }

    /// Pairs of the roots and quotients that are still alone
    fn left(&mut self, nodes: &[Value]) {
        let alone: Vec<Value> = nodes.iter().rev().copied().filter(|&v| slow(self.f.node(v)) && self.group(v) == NONE).take(16).collect();
        for (i, &b) in alone.iter().enumerate() {
            for &a in &alone[i + 1..] {
                if self.group(b) == NONE && self.group(a) == NONE && self.alike(a, b) && self.independent(&[a, b]) { self.tree(&[a, b]); }
            }
        }
    }

    fn stored(&self, v: Value) -> Value { match self.f.node(v).op { Op::Store { a, .. } => a, _ => unreachable!() } }
    /// The tree above these
    fn root(&mut self, lanes: &[Value]) -> u32 {
        let len = self.groups.len();
        let root = if self.place_of[lanes[0].0 as usize] == NONE { self.build(lanes, 0) } else {
            let g = self.push(Kind::Store, lanes);
            let values: Vec<Value> = lanes.iter().map(|&v| self.stored(v)).collect();
            self.groups[g as usize].kids[0] = if values.iter().all(|&a| self.f.ty(a) == self.f.ty(values[0])) { self.build(&values, 0) } else { NONE };
            g
        };
        self.budget -= (self.groups.len().max(len) - self.first) as i64;
        root
    }
    /// Builds the tree above these, and keeps it if it saves enough.
    fn tree(&mut self, lanes: &[Value]) -> bool {
        if self.budget <= 0 || lanes.iter().any(|&v| self.group(v) != NONE) { return false }
        let len = self.groups.len();
        let root = self.root(lanes);
        let new = &self.groups[len..];
        let total = self.saved();
        let saves = total - self.total;
        let top = &self.groups[root as usize];
        // What is stored may be a group already.
        let does = |k: u32| k != NONE && self.groups[k as usize].kind == Kind::Do;
        let good = top.owns() && (top.kind != Kind::Store || top.kids[0] != NONE) && (does(root) || does(top.kids[0]) || new.iter().any(|g| g.kind == Kind::Do)) && saves >= ENOUGH && (!self.careful || self.order().is_some());
        if good { (self.trees, self.total) = (self.trees + 1, total) } else {
            // Others may need these numbers side by side as well.
            if self.groups[root as usize].kind == Kind::Store && self.groups[len..].iter().any(|g| g.kind == Kind::Do && g.lanes().iter().all(|v| self.need[v.0 as usize] > 0)) { self.refused.push(lanes.to_vec()) }
            self.undo(len)
        }
        good
    }
    /// Trees that save too little alone, because what they compute is needed outside of them, but enough together:
    /// `a.x += dx * f; a.y += dy * f; b.x -= dx * f; b.y -= dy * f;`
    fn together(&mut self) {
        let refused = std::mem::take(&mut self.refused);
        for i in 0..refused.len() {
            let (len, before, mut count) = (self.groups.len(), self.total, 0);
            for lanes in refused[i..].iter().take(TOGETHER) {
                if self.budget <= 0 { break }
                if lanes.iter().any(|&v| self.group(v) != NONE) { if count == 0 { break } else { continue } }
                let from = self.groups.len();
                self.root(lanes);
                let total = self.saved();
                if count > 0 && total <= self.total { self.undo(from) } else { (self.total, count) = (total, count + 1) }
            }
            if count > 1 && self.total - before >= ENOUGH * count && (!self.careful || self.order().is_some()) { self.trees += count } else { self.undo(len); self.total = before }
        }
    }

    /// Another way to make the vector `v` of these values, if that saves enough.
    fn given(&mut self, v: Value, lanes: &[Value]) {
        if self.budget <= 0 || lanes[1..].iter().all(|&l| l == lanes[0]) { return }
        let len = self.groups.len();
        let kid = self.build(lanes, 0);
        // It may be there already.
        let good = matches!(self.groups[kid as usize].kind, Kind::Do | Kind::Load | Kind::Low | Kind::High);
        if good {
            let mut g = Group { kind: Kind::Given, n: lanes.len(), lanes: [lanes[0]; 4], own: !0, kids: [kid, NONE], other: v.0, loose: false };
            g.lanes[..lanes.len()].copy_from_slice(lanes);
            self.groups.push(g);
            self.apply(self.groups.len() as u32 - 1);
        }
        self.budget -= (self.groups.len() - self.first) as i64;
        let total = self.saved();
        if good && total - self.total >= ENOUGH && (!self.careful || self.order().is_some()) { (self.trees, self.total) = (self.trees + 1, total) } else { self.undo(len) }
    }
    /// The nodes that a `Given` stands for.
    fn instead(&self, g: &Group) -> impl Iterator<Item = Value> + use<> {
        let v = Value(g.other);
        let parts = match self.f.node(v).op { Op::Join { a, b } if g.n == 4 => [Some(a), Some(b)], _ => [None; 2] };
        parts.into_iter().flatten().chain([v])
    }

    fn push(&mut self, kind: Kind, of: &[Value]) -> u32 { self.push_some(kind, of, !0) }
    fn push_some(&mut self, kind: Kind, of: &[Value], own: u8) -> u32 {
        let g = self.groups.len() as u32;
        let mut lanes = [of[0]; 4];
        lanes[..of.len()].copy_from_slice(of);
        self.groups.push(Group { kind, n: of.len(), lanes, own, kids: [NONE; 2], other: NONE, loose: false });
        self.apply(g);
        g
    }
    fn apply(&mut self, g: u32) {
        self.count(g, -1);
        if self.groups[g as usize].kind == Kind::Given { for v in self.instead(&self.groups[g as usize]) { self.group_of[v.0 as usize] = g } }
        let x = &mut self.groups[g as usize];
        if matches!(x.kind, Kind::Join | Kind::Table) { x.other = std::mem::replace(&mut self.join_of[x.lanes[0].0 as usize], g) }
        if x.owns() { for (_, v) in x.mine() { self.group_of[v.0 as usize] = g } }
    }
    /// Who needs single values because of this group (`by` = -1), or without it (1).
    fn count(&mut self, g: u32, by: i32) {
        let g = self.groups[g as usize];
        for (_, v) in g.mine() {
            match g.kind {
                Kind::Do => self.f.node(v).op.operands(&self.f.pool, |u| self.need[u.0 as usize] += by),
                Kind::Store => if let Op::Store { a, .. } = self.f.node(v).op { self.need[a.0 as usize] += by },
                // Of four, the two halves count for themselves.
                Kind::Join if g.n == 2 => self.need[v.0 as usize] -= by,
                Kind::Given => self.need[v.0 as usize] += by,
                _ => {}
            }
        }
    }
    fn undo(&mut self, len: usize) {
        self.forget(len, self.groups.len());
        self.groups.truncate(len);
    }
    fn forget(&mut self, from: usize, to: usize) {
        for g in (from..to).rev() {
            self.count(g as u32, 1);
            let x = self.groups[g];
            if matches!(x.kind, Kind::Join | Kind::Table) { self.join_of[x.lanes[0].0 as usize] = if (x.other as usize) < from { x.other } else { NONE } }
            if x.owns() { for (_, v) in x.mine() { self.group_of[v.0 as usize] = NONE } }
            if x.kind == Kind::Given { for v in self.instead(&x) { self.group_of[v.0 as usize] = NONE } }
        }
    }

    fn known(&mut self, l: &[Value]) -> Option<u32> {
        let g = self.group(l[0]);
        if g != NONE && g as usize >= self.first && (self.within || !self.groups[g as usize].loose) {
            let x = self.groups[g as usize];
            if x.lanes() == l { return Some(g) }
            if x.n == 4 && l.len() == 2 {
                for (kind, at) in [(Kind::Low, 0), (Kind::High, 2)] {
                    if &x.lanes[at..at + 2] != l { continue }
                    if let Some(i) = self.groups[g as usize..].iter().position(|g| g.kind == kind && g.lanes() == l) { return Some((g as usize + i) as u32) }
                    let new = self.push(kind, l);
                    (self.groups[new as usize].kids[0], self.groups[new as usize].loose) = (g, x.loose);
                    return Some(new)
                }
            }
        }
        let mut g = self.join_of[l[0].0 as usize];
        while g != NONE && g as usize >= self.first {
            let x = &self.groups[g as usize];
            if x.lanes() == l && (self.within || !x.loose) { return Some(g) }
            g = self.groups[g as usize].other;
        }
        None
    }

    /// The group whose lanes are these values. All are of one type.
    fn build(&mut self, l: &[Value], depth: u32) -> u32 {
        if let Some(g) = self.known(l) { return g }
        let f = self.f;
        let node = |v: Value| f.node(v);
        let constant = |v: Value| matches!(node(v).op, Op::Const(_));
        // ARM64 multiplies with one number without making a vector of it.
        if l.iter().all(|&v| constant(v)) && (self.x64 || l.iter().any(|&v| v != l[0])) { return self.push(Kind::Table, l) }
        let free = depth < DEPTH && (0..l.len()).all(|i| self.here(l[i]) && self.group(l[i]) == NONE && !l[..i].contains(&l[i]));
        if free && l.iter().all(|&v| matches!(node(v).op, Op::Load { .. })) {
            if l.windows(2).all(|w| self.next(w[0], w[1])) && !self.apart.contains(&l[0]) && !self.doubtful(l) && !self.halting(l) { return self.push(Kind::Load, l) }
        } else if free && arithmetic(node(l[0])) && l[1..].iter().all(|&v| self.alike(l[0], v)) && self.independent(l) {
            return self.operation(l, !0, depth)
        } else if l.len() == 4 && depth < DEPTH && let Some(own) = self.nearly(l) {
            return self.operation(l, own, depth)
        }
        if l.len() == 4 {
            let (low, high) = (self.build(&l[..2], depth + 1), self.build(&l[2..], depth + 1));
            let g = self.push(Kind::Join, l);
            self.groups[g as usize].kids = [low, high];
            self.groups[g as usize].loose = self.groups[low as usize].loose || self.groups[high as usize].loose;
            return g
        }
        self.push(Kind::Join, l)
    }
    fn alike(&self, a: Value, b: Value) -> bool {
        let (x, y) = (self.f.node(a), self.f.node(b));
        x.ty == y.ty && match (x.op, y.op) {
            (Op::Bin { op: p, .. }, Op::Bin { op: q, .. }) => p == q,
            (Op::Neg { .. }, Op::Neg { .. }) => true,
            (Op::Float { op: p, .. }, Op::Float { op: q, .. }) => p == q,
            _ => false,
        }
    }
    /// The operation of all these, of which those in `own` have been single operations so far.
    fn operation(&mut self, l: &[Value], own: u8, depth: u32) -> u32 {
        let f = self.f;
        let g = self.push_some(Kind::Do, l, own);
        let (mut a, mut b, mut two) = ([l[0]; 4], [l[0]; 4], false);
        for (i, &v) in l.iter().enumerate() {
            let other = !l.iter().enumerate().any(|(k, &u)| u == v && own >> k & 1 != 0);
            // One that is not made by it stands for itself times 1.
            match f.node(v).op {
                _ if other => {
                    self.groups[g as usize].loose |= !quiet(f, v);
                    let turn = i > 0 && self.fit(a[i - 1], self.unit, 2) + self.fit(b[i - 1], v, 2) > self.fit(a[i - 1], v, 2) + self.fit(b[i - 1], self.unit, 2);
                    (a[i], b[i], two) = if turn { (self.unit, v, true) } else { (v, self.unit, true) };
                }
                Op::Bin { op, a: x, b: y, .. } => {
                    // The operands in the order that fits those of the lane before
                    let turn = matches!(op, BinOp::Add | BinOp::Mul) && i > 0 && {
                        let (p, q) = (a[i - 1], b[i - 1]);
                        self.fit(p, y, 2) + self.fit(q, x, 2) > self.fit(p, x, 2) + self.fit(q, y, 2)
                    };
                    let (x, y) = if turn { (y, x) } else { (x, y) };
                    (a[i], b[i], two) = (x, y, true);
                }
                Op::Neg { a: x, .. } | Op::Float { a: x, .. } => a[i] = x,
                _ => unreachable!(),
            }
        }
        // What comes out of `Neg` still has the bits that went in.
        let within = std::mem::replace(&mut self.within, two || matches!(f.node(self.groups[g as usize].one()).op, Op::Float { .. }));
        let first = self.build(&a[..l.len()], depth + 1);
        let second = if two { self.build(&b[..l.len()], depth + 1) } else { NONE };
        self.within = within;
        self.groups[g as usize].kids = [first, second];
        g
    }
    /// Can one operation make these four, though they are not all made by it? The same one may be there twice, and what
    /// is not multiplied may be multiplied by 1, if that keeps all of its bits or only arithmetic sees it. Those that go away then.
    fn nearly(&mut self, l: &[Value]) -> Option<u8> {
        let f = self.f;
        let open = |p: &Self, v: Value| p.here(v) && p.group(v) == NONE && arithmetic(f.node(v)) && matches!(f.node(v).op, Op::Bin { .. });
        let times = |v: Value| matches!(f.node(v).op, Op::Bin { op: BinOp::Mul, .. });
        let one = *l.iter().find(|&&v| open(self, v) && times(v)).or_else(|| l.iter().find(|&&v| open(self, v)))?;
        let (mut own, mut done, mut others) = (0, vec![], vec![]);
        for (i, &v) in l.iter().enumerate() {
            if l[..i].contains(&v) { continue }
            if open(self, v) && self.alike(one, v) { own |= 1 << i; done.push(v) } else if times(one) && self.unit.0 != NONE && (self.within || quiet(f, v)) { others.push(v) } else { return None }
        }
        let first = done.iter().map(|v| self.level[v.0 as usize]).min()?;
        (done.len() > 1 && others.iter().all(|&v| !self.here(v) || self.level[v.0 as usize] < first) && self.independent(&done)).then_some(own)
    }
    /// How well these go together as neighbours.
    fn fit(&self, a: Value, b: Value, depth: u32) -> i32 {
        if a == b { return 3 }
        let g = self.group(a);
        if g != NONE && g as usize >= self.first { return if self.groups[g as usize].lanes().windows(2).any(|w| w == [a, b]) { 12 } else { 0 } }
        if !self.here(a) || !self.here(b) || self.group(b) != NONE { return 0 }
        match (self.f.node(a).op, self.f.node(b).op) {
            (Op::Load { .. }, Op::Load { .. }) => if self.next(a, b) { 8 } else { 0 },
            (Op::Const(_), Op::Const(_)) => 1,
            (x, y) if self.alike(a, b) => 2 + if depth == 0 { 0 } else {
                match (x, y) {
                    (Op::Bin { op, a, b, .. }, Op::Bin { a: c, b: d, .. }) => {
                        let straight = self.fit(a, c, depth - 1) + self.fit(b, d, depth - 1);
                        if matches!(op, BinOp::Add | BinOp::Mul) { straight.max(self.fit(a, d, depth - 1) + self.fit(b, c, depth - 1)) } else { straight }
                    }
                    (Op::Neg { a, .. } | Op::Float { a, .. }, Op::Neg { a: b, .. } | Op::Float { a: b, .. }) => self.fit(a, b, depth - 1),
                    _ => 0,
                }
            },
            _ => 0,
        }
    }
    /// Is none of these computed from another? Yes only if that is found out soon.
    fn independent(&mut self, l: &[Value]) -> bool {
        let level = |v: Value| self.level[v.0 as usize];
        let first = l.iter().map(|&v| level(v)).min().unwrap();
        if l.iter().all(|&v| level(v) == first) { return true }
        self.epoch += 2;
        let (f, seen) = (self.f, self.epoch);
        let mut todo = l.to_vec();
        let mut at = 0;
        let mut good = true;
        while at < todo.len() && good {
            f.node(todo[at]).op.operands(&f.pool, |u| {
                if self.level[u.0 as usize] < first || !self.here(u) || self.mark[u.0 as usize] == seen { return }
                self.mark[u.0 as usize] = seen;
                good &= !l.contains(&u);
                todo.push(u);
            });
            at += 1;
            good &= todo.len() < 200;
        }
        self.budget -= at as i64;
        good
    }

    /// Would the processor have to wait for stores to the places of these loads? It takes what was written just before from
    /// the store, but only from one, and not before several are done.
    fn halting(&self, l: &[Value]) -> bool {
        let first = self.place(l[0]);
        if first.index == Index::Other { return true }
        let here = self.block_of[l[0].0 as usize];
        let depth = self.depth[here as usize];
        // Is this the same place as in the loads, and written not long before?
        let same = |q: &Place| q.base == first.base && q.index == first.index;
        let recent = |s: Value| {
            let of = self.block_of[s.0 as usize];
            self.depth[of as usize] >= depth && (self.pos[s.0 as usize] < self.pos[l[0].0 as usize] || self.again(first, here, of))
        };
        let size = first.size as i64;
        // A copy writes 16 bytes at a time.
        let parted = |start: i64| (first.off - start).rem_euclid(16) + l.len() as i64 * size > 16;
        if self.copies.iter().any(|(c, q)| same(q) && parted(q.off) && first.off + l.len() as i64 * size > q.off && first.off < q.off.saturating_add(q.size as i64) && recent(*c)) { return true }
        self.stores.iter().any(|&(s, part)| {
            let q = self.place(s);
            if !same(q) { return false }
            let d = q.off.wrapping_sub(first.off);
            if d <= -(q.size as i64) || d >= l.len() as i64 * size || !recent(s) { return false }
            if q.size as i64 != size || d % size != 0 { return true }
            let k = (d / size) as usize;
            let g = self.group(s);
            if g != NONE {
                let x = &self.groups[g as usize];
                return !(x.n >= l.len() && x.lanes().iter().position(|&x| x == s).unwrap() % l.len() == k)
            }
            !self.hopeful || !(0..l.len()).all(|j| j == k || self.stores.iter().any(|&(t, other)| {
                let r = self.place(t);
                other == part && same(r) && r.size == q.size && r.off == q.off + (j as i64 - k as i64) * size
            }))
        })
    }
    /// Can a store in block `b`, behind a load in block `a`, be to the same place that is read in the next turn of a loop?
    fn again(&self, p: &Place, a: u32, b: u32) -> bool {
        let Some(loops) = &self.loops else { return false };
        let mut l = loops.of[a as usize];
        while l != NONE && !loops.within(loops.of[b as usize], l) { l = loops.parent[l as usize] }
        let moves = |v: Value| loops.within(loops.of[self.block_of[v.0 as usize] as usize], l);
        l != NONE && !matches!(p.base, Base::At(v) if moves(v)) && !matches!(p.index, Index::Scaled(v, _) if moves(v))
    }
    /// May the caller, or a function called here, have written the thing that is read here just before? Then each number may
    /// come from its own store: most likely where it is only read, as the operands of a product of two matrices, which are
    /// often results themselves. Otherwise it may be a copy, and 16 bytes that begin elsewhere than its pieces have to wait.
    fn doubtful(&self, l: &[Value]) -> bool {
        let p = self.place(l[0]);
        let given = match p.base { Base::At(v) => self.f.blocks[0].params.contains(&v), Base::Own(_) => true, _ => false };
        let once = || self.depth[self.block_of[l[0].0 as usize] as usize] == 0;
        given && p.index == Index::No && (p.off.rem_euclid(16) + (l.len() as u64 * p.size) as i64 > 16 || once() && !self.stores.iter().any(|s| self.place(s.0).base == p.base))
    }

    /// What the groups of this part save.
    fn saved(&self) -> i32 {
        let slow = if self.x64 { 8 } else { 2 };
        self.groups[self.first..].iter().map(|g| {
            let less = g.mine().count() as i32 - 1;
            let alone = |f: &dyn Fn(usize) -> i32| g.mine().filter(|(_, v)| self.need[v.0 as usize] > 0).map(|(i, _)| f(i)).sum::<i32>();
            let shared = || self.generous && g.lanes().iter().all(|v| self.need[v.0 as usize] == self.need[g.lanes[0].0 as usize]);
            // ARM64 multiplies with one number for all lanes, and adds the two lanes of a vector.
            let equal = |k: u32| !self.x64 && k != NONE && self.equal(k);
            let copied = match g.kind {
                Kind::Do => { let k = g.kids.iter().filter(|&&k| equal(k)).count() as i32; if matches!(self.f.node(g.one()).op, Op::Bin { op: BinOp::Mul, .. }) { k / 2 } else { k } }
                Kind::Store => equal(g.kids[0]) as i32,
                Kind::Join if g.n == 4 && !self.equal_lanes(g) => equal(g.kids[0]) as i32 + equal(g.kids[1]) as i32,
                _ => 0,
            };
            let [a, b, ..] = g.lanes.map(|v| v.0 as usize);
            let summed = !self.x64 && g.n == 2 && self.need[a] == 1 && self.need[b] == 1 && self.added_to[a] == g.lanes[1];
            -2 * copied + match g.kind {
                Kind::Load if shared() => self.x64 as i32 * less,
                Kind::Do => less * match self.f.node(g.one()).op { Op::Float { .. } | Op::Bin { op: BinOp::Div, .. } => slow, _ => 2 } - if summed { 1 } else { alone(&|i| [1, 2, 2, 3][i]) },
                // ARM64 loads and stores two at once. Those that are needed alone are loaded alone too.
                Kind::Load => if self.x64 { less - alone(&|_| 1) } else { -((alone(&|_| 1) > 0) as i32) },
                Kind::Store => if self.x64 { less * 2 } else { less },
                Kind::Join if !self.x64 && self.equal_lanes(g) => 0,
                // The second one is loaded to its place.
                Kind::Join if self.x64 && self.near(g) => -1,
                Kind::Join | Kind::High => -2,
                Kind::Given => 2 * less,
                Kind::Low => -1,
                Kind::Table => self.x64 as i32 - 1,
            }
        }).sum()
    }

    fn equal(&self, g: u32) -> bool { self.equal_lanes(&self.groups[g as usize]) }
    fn equal_lanes(&self, g: &Group) -> bool { g.kind == Kind::Join && g.lanes().iter().all(|&v| v == g.lanes[0]) }
    /// Are these two loads of f64 next to each other, which nothing else needs?
    fn near(&self, g: &Group) -> bool {
        let l = g.lanes();
        l.len() == 2 && l.iter().all(|&v| self.f.ty(v) == Ty::F64 && self.need[v.0 as usize] == 1 && matches!(self.f.node(v).op, Op::Load { .. })) && self.next(l[0], l[1])
    }

    fn touching(&mut self, nodes: &[Value]) {
        self.touching.clear();
        for &v in nodes {
            if self.place_of[v.0 as usize] == NONE && !panics(self.f.node(v)) { continue }
            self.touch_of[v.0 as usize] = self.touching.len() as u32;
            self.touching.push(v);
        }
    }
    /// Does `v`, which touches memory or may panic, have to stay behind `u`?
    fn waits(&self, v: Value, u: Value) -> bool {
        let f = self.f;
        let store = |v: Value| matches!(f.node(v).op, Op::Store { .. });
        let load = |v: Value| matches!(f.node(v).op, Op::Load { .. });
        match (load(u), load(v)) {
            (true, true) => false,
            // A load may move down below a check, but not up.
            (true, false) => store(v) && Write::At(*self.place(v)).hits(self.place(u), &self.slots),
            (false, true) => !store(u) || Write::At(*self.place(u)).hits(self.place(v), &self.slots),
            (false, false) => !store(u) || !store(v) || mem::overlap(self.place(u), self.place(v), &self.slots),
        }
    }

    /// Does this load stay besides that of its group?
    fn stays(&self, v: Value) -> bool { let g = self.group(v); g == NONE || self.groups[g as usize].kind == Kind::Load && self.need[v.0 as usize] > 0 }

    /// An order in which everything stands behind what it needs. Groups stand as late as they can.
    fn order(&mut self) -> Option<Vec<u32>> {
        let part = self.parts[self.now];
        self.budget -= (part.to - part.from) as i64;
        self.epoch += 2;
        let n = self.f.nodes.len() as u32;
        self.mark.resize(n as usize + self.groups.len(), 0);
        let mut out = Vec::with_capacity(part.to - part.from);
        let (mut stack, mut list) = (vec![], vec![]);
        if self.early {
            for i in part.from..part.to {
                let (v, g) = (self.all[i], self.group(self.all[i]));
                if slow(self.f.node(v)) { self.visit(if g == NONE { v.0 } else { n + g }, &mut out, &mut stack, &mut list)? }
            }
        }
        for i in part.from..part.to {
            let v = self.all[i];
            let g = self.group(v);
            if self.stays(v) { self.visit(v.0, &mut out, &mut stack, &mut list)? }
            // A lane that is only multiplied by 1 may come from elsewhere.
            if g != NONE && self.groups[g as usize].mine().all(|(_, u)| self.pos[u.0 as usize] <= i as u32 || !self.here(u)) { self.visit(n + g, &mut out, &mut stack, &mut list)? }
        }
        Some(out)
    }
    /// By how many numbers there are too few registers, summed up over the nodes in this order.
    fn crowded(&mut self, order: &[u32]) -> u32 {
        let n = self.f.nodes.len();
        let room = if self.x64 { 14 } else { 30 };
        self.mark.resize(n + self.groups.len(), 0);
        self.epoch += 2;
        let (live, mut now, mut sum) = (self.epoch, 0u32, 0);
        // What is needed behind the part
        let mut uses = vec![];
        for &x in order { self.reads(x, true, &mut uses) }
        for &x in &uses { if (x as usize) < n { self.need[x as usize] -= 1 } }
        for &x in order { if (x as usize) < n && self.number(x) && self.need[x as usize] > 0 { self.mark[x as usize] = live; now += 1 } }
        for &x in &uses { if (x as usize) < n { self.need[x as usize] += 1 } }
        for &x in order.iter().rev() {
            if self.mark[x as usize] == live && self.number(x) { self.mark[x as usize] = 0; now -= 1 }
            uses.clear();
            self.reads(x, true, &mut uses);
            for &u in &uses { if self.mark[u as usize] != live && self.number(u) { self.mark[u as usize] = live; now += 1 } }
            sum += now.saturating_sub(room);
        }
        sum
    }
    /// Does this node or group take a register for floating-point numbers?
    fn number(&self, x: u32) -> bool { self.f.nodes.get(x as usize).is_none_or(|n| n.ty.is_float() && !matches!(n.op, Op::Const(_))) }
    fn visit(&mut self, item: u32, out: &mut Vec<u32>, stack: &mut Vec<(u32, usize, usize)>, list: &mut Vec<u32>) -> Option<()> {
        let (open, done) = (self.epoch, self.epoch + 1);
        if self.mark[item as usize] == done { return Some(()) }
        self.mark[item as usize] = open;
        stack.clear();
        list.clear();
        self.needs(item, list);
        stack.push((item, 0, 0));
        while let Some(top) = stack.last_mut() {
            if top.2 == list.len() {
                self.mark[top.0 as usize] = done;
                out.push(top.0);
                list.truncate(top.1);
                stack.pop();
                continue
            }
            let next = list[top.2];
            top.2 += 1;
            match self.mark[next as usize] {
                m if m == done => {}
                m if m == open => return None,
                _ => {
                    self.mark[next as usize] = open;
                    // The rest of the list of the one below comes after this.
                    let start = list.len();
                    self.needs(next, list);
                    stack.push((next, start, start));
                }
            }
        }
        Some(())
    }
    /// The values that a node or group works on: those of the part, or all.
    fn reads(&self, item: u32, all: bool, list: &mut Vec<u32>) {
        let (f, n) = (self.f, self.f.nodes.len() as u32);
        // A single value
        let mut value = |u: Value| if self.here(u) { list.push(if self.stays(u) { u.0 } else { n + self.group(u) }) } else if all { list.push(u.0) };
        if item < n {
            f.node(Value(item)).op.operands(&f.pool, &mut value);
        } else {
            let g = &self.groups[(item - n) as usize];
            match g.kind {
                Kind::Join if g.n == 2 => g.lanes().iter().for_each(|&u| value(u)),
                Kind::Load | Kind::Store => if let Op::Load { addr, .. } | Op::Store { addr, .. } = f.node(g.lanes[0]).op { value(addr) },
                _ => {}
            }
            list.extend(g.kids.iter().filter(|&&k| k != NONE).map(|&k| n + k));
        }
    }
    /// What has to stand before a node or group.
    fn needs(&self, item: u32, list: &mut Vec<u32>) {
        self.reads(item, false, list);
        let n = self.f.nodes.len() as u32;
        let own = [Value(item)];
        let lanes: &[Value] = if item < n { &own } else { let g = &self.groups[(item - n) as usize]; if matches!(g.kind, Kind::Load | Kind::Store) { g.lanes() } else { &[] } };
        for &v in lanes {
            let t = self.touch_of[v.0 as usize];
            if t == NONE { continue }
            // What stands in the new order already is in front of this.
            let open = |x: u32| x != item && self.mark[x as usize] != self.epoch + 1;
            for &u in &self.touching[..t as usize] {
                let g = self.group(u);
                let (single, group) = (self.stays(u) && open(u.0), g != NONE && open(n + g));
                if (single || group) && self.waits(v, u) {
                    if single { list.push(u.0) }
                    if group { list.push(n + g) }
                }
            }
        }
    }
}

struct Writer<'a> { f: &'a mut Func, groups: &'a [Group], group_of: &'a [u32], made: Vec<Value>, halves: Vec<[Value; 2]>, rep: Vec<Value>, out: Vec<Value>,
    /// The constants of all vectors, and the address of them in this part
    table: Vec<u8>, table_at: Value }

/// Puts the new nodes into the blocks.
fn write(f: &mut Func, orders: Vec<(Part, Vec<u32>)>, groups: &[Group], group_of: &[u32], need: &[i32]) {
    let n = f.nodes.len();
    let none = Value(NONE);
    let rep = identity(n);
    let mut w = Writer { f, groups, group_of, made: vec![none; groups.len()], halves: vec![[none; 2]; groups.len()], rep, out: vec![], table: vec![], table_at: none };
    let mut start = vec![0; w.f.blocks.len()];
    let mut at = 0;
    for (b, bl) in w.f.blocks.iter().enumerate() { start[b] = at; at += bl.nodes.len() }
    // From the last one on, so that the places of the others stay.
    for (part, order) in orders.into_iter().rev() {
        w.out.clear();
        w.table_at = none;
        for &x in &order {
            if (x as usize) < n {
                w.singles(Value(x));
                w.out.push(Value(x));
            } else { w.group(x as usize - n) }
        }
        // What is needed behind this part
        for &x in &order {
            if x as usize >= n && groups[x as usize - n].kind == Kind::Do { for (_, v) in groups[x as usize - n].mine() { if need[v.0 as usize] > 0 { w.single(v) } } }
        }
        let (from, to) = (part.from - start[part.block], part.to - start[part.block]);
        w.f.blocks[part.block].nodes.splice(from..to, w.out.drain(..));
    }
    let Writer { f, mut rep, table, .. } = w;
    if !table.is_empty() { f.tables.push(std::sync::Arc::new(tovi_ir::Table { bytes: table, ..Default::default() })) }
    rep.extend((rep.len() as u32..f.nodes.len() as u32).map(Value));
    rewrite(f, &rep);
    recycle(rep);
}

impl Writer<'_> {
    fn node(&mut self, op: Op, ty: Ty) -> Value {
        let v = Value(self.f.nodes.len() as u32);
        self.f.nodes.push(Node { op, ty });
        self.out.push(v);
        v
    }
    /// Takes out what `v` needs of vectors.
    fn singles(&mut self, v: Value) {
        let mut l = vec![];
        self.f.node(v).op.operands(&self.f.pool, |u| l.push(u));
        for u in l { self.single(u) }
    }
    fn single(&mut self, v: Value) {
        let Some(&g) = self.group_of.get(v.0 as usize) else { return };
        if g == NONE || self.groups[g as usize].kind != Kind::Do || self.rep[v.0 as usize] != v || self.made[g as usize].0 == NONE { return }
        let x = self.groups[g as usize];
        let mut i = x.lanes().iter().position(|&u| u == v).unwrap();
        let mut a = self.made[g as usize];
        if x.n == 4 {
            let half = &self.halves[g as usize][i / 2];
            a = if half.0 != NONE { *half } else {
                let half = self.node(Op::Half { a, high: i >= 2 }, Ty::F32x2);
                self.halves[g as usize][i / 2] = half;
                half
            };
            i %= 2;
        }
        let ty = self.f.ty(v);
        self.rep[v.0 as usize] = self.node(Op::Half { a, high: i == 1 }, ty);
    }
    fn group(&mut self, g: usize) {
        let x = self.groups[g];
        let kid = |w: &Self, i: usize| if x.kids[i] == NONE { Value(NONE) } else { w.made[x.kids[i] as usize] };
        let (a, b) = (kid(self, 0), kid(self, 1));
        let first = self.f.node(x.one()).op;
        let one = self.f.ty(x.lanes[0]);
        let ty = if x.kind == Kind::Store { Ty::Unit } else { let two = one.twice().unwrap(); if x.n == 4 { two.twice().unwrap() } else { two } };
        let op = match (x.kind, first) {
            (Kind::Table, _) => {
                let mut bytes = vec![];
                for &v in x.lanes() { if let Op::Const(c) = self.f.node(v).op { bytes.extend_from_slice(&c.to_le_bytes()[..one.size() as usize]) } }
                let off = (0..self.table.len()).step_by(8).find(|&at| self.table[at..].starts_with(&bytes)).unwrap_or(self.table.len());
                if off == self.table.len() { self.table.extend(bytes) }
                if self.table_at.0 == NONE { self.table_at = self.node(Op::TableAddr(self.f.tables.len() as u32), Ty::Usize) }
                Op::Load { addr: self.table_at, off: off as i32 }
            }
            (Kind::Do, Op::Bin { op, trap, loc, .. }) => Op::Bin { op, a, b, trap, loc },
            (Kind::Do, Op::Neg { trap, loc, .. }) => Op::Neg { a, trap, loc },
            (Kind::Do, Op::Float { op, .. }) => Op::Float { op, a },
            (Kind::Load, op) => op,
            (Kind::Store, Op::Store { addr, off, .. }) => Op::Store { addr, off, a },
            (Kind::Join, _) if x.n == 4 => Op::Join { a, b },
            (Kind::Join, _) => { self.single(x.lanes[0]); self.single(x.lanes[1]); Op::Join { a: x.lanes[0], b: x.lanes[1] } }
            (Kind::Low | Kind::High, _) => Op::Half { a, high: x.kind == Kind::High },
            (Kind::Given, _) => { self.rep[x.other as usize] = a; self.made[g] = a; return }
            _ => unreachable!("{x:?}"),
        };
        self.made[g] = self.node(op, ty);
    }
}
