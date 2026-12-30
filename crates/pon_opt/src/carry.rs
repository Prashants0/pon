//! A place in memory that a loop reads and writes, always at the same address,
//! is carried through the loop in a register: read before it and written after.
//!
//! This only moves the place into a new slot for the time of the loop;
//! `promote` then turns the slot into a value.
//!
//! What makes it safe: the loop's first block uses the place before anything
//! can end the program or the loop, or it is in a slot and was used before the
//! loop, or a parameter promises it, so it exists and was written; nothing else
//! in the loop can touch it; and on every way out of the loop it has been
//! written, unless it is in a slot or promised to nobody else, so writing it
//! once more is allowed. Where the program panics and nothing is cleaned up,
//! nobody looks at memory again. Otherwise a panic is a way out like others, or,
//! in the middle of a block, something that reads the place. What is only read
//! by others can be carried too, but each write to it stays.
use crate::cfg::*;
use crate::mem::{self, Base, Checked, Index, Lent, Place, Slots, Write};
use crate::walk::Range;
use pon_ir::{Slot, SlotId, Ty};
use pon_ssa::{Block, BlockId, Edge, Func, Node, Op, Term, Value};

/// Places carried through one loop, and accesses looked at in one.
const MOST: usize = 6;
const MAX_ACCESSES: usize = 200;

#[derive(Clone, Copy)]
struct Access { v: Value, block: u32, place: Place, addr: Value, off: i32, ty: Ty, store: bool }

impl Access {
    /// Slot, offset and type, if the place is in a slot and always the same.
    fn in_slot(&self) -> Option<(u32, i64, u32)> {
        match (self.place.base, self.place.index) { (Base::Slot(s), Index::No) => Some((s, self.place.off, self.ty as u32)), _ => None }
    }
}

/// What a loop does to memory, with the loops inside it.
#[derive(Clone, Default)]
struct Use {
    single: Vec<Access>,
    /// What everything else touches, which is not carried, and whether it is written.
    other: Vec<(Write, bool)>,
    exits: Vec<u32>,
}

/// Returns whether anything changed. `range` may be shorter than the list of nodes.
pub fn carry(f: &mut Func, lent: &[Lent], range: &[Range]) -> bool {
    let n = f.blocks.len();
    if !f.blocks.iter().enumerate().any(|(b, bl)| bl.term.edges().any(|e| e.to.0 as usize <= b)) { return false }
    if !f.blocks.iter().any(|b| b.nodes.iter().any(|&v| matches!(f.node(v).op, Op::Store { .. }))) { return false }
    let preds = Preds::new(f);
    let dom = Dom::new(n, &preds);
    let loops = Loops::new(n, &preds, &dom);
    let slots = Slots::all(f, lent);
    let cleanup = pon_ir::cleanup();
    let mut uses = vec![Use::default(); loops.header.len()];
    // Places in slots and the blocks that use them.
    let mut used: Vec<((u32, i64, u32), u32)> = vec![];
    // The loop in which each value is made.
    let mut of = vec![NONE; f.nodes.len()];
    for (b, bl) in f.blocks.iter().enumerate() {
        for v in bl.params.iter().chain(&bl.nodes) { of[v.0 as usize] = loops.of[b] }
        let each = |uses: &mut Vec<Use>, add: &dyn Fn(&mut Use)| { let mut l = loops.of[b]; while l != NONE { add(&mut uses[l as usize]); l = loops.parent[l as usize] } };
        let mut checked = Checked::default();
        for &v in &bl.nodes {
            let op = f.node(v).op;
            checked.pass(f, &op);
            let limits = |v: Value| checked.range(f, v).or(range.get(v.0 as usize).and_then(|r| r.small()));
            match op {
                Op::Load { addr, off } | Op::Store { addr, off, .. } => {
                    let (ty, store) = if let Op::Store { a, .. } = op { (f.ty(a), true) } else { (f.ty(v), false) };
                    let a = Access { v, block: b as u32, place: mem::place(f, &slots, addr, off as i64, ty.size() as u64, limits), addr, off, ty, store };
                    if let Some(k) = a.in_slot() { used.push((k, b as u32)) }
                    each(&mut uses, &|u| u.single.push(a));
                }
                op => mem::touches(f, &slots, lent, &op, f.ty(v), limits, |w, _, writes| each(&mut uses, &|u| if !u.other.contains(&(w, writes)) { u.other.push((w, writes)) })),
            }
        }
        for (side, e) in bl.term.edges().enumerate() {
            let to = e.to.0 as usize;
            // A panic prints what it was given, not what is in memory.
            if !cleanup && matches!(f.blocks[to].term, Term::Panic { .. }) && f.blocks[to].nodes.is_empty() { continue }
            let mut l = loops.of[b];
            while l != NONE && !loops.within(loops.of[to], l) { uses[l as usize].exits.push((b * 2 + side) as u32); l = loops.parent[l as usize] }
        }
    }
    used.sort_unstable();
    let mut done = vec![false; f.nodes.len()];
    // What to do on edges: first what leaving a loop asks for, then what
    // entering the next one does.
    let mut on_edge: Vec<(u32, [Vec<Value>; 2])> = vec![];
    let mut first: Vec<Value> = vec![];
    // The same store to a slot, after this one.
    let mut both: Vec<(u32, Value, Value)> = vec![];
    // Outer loops first.
    for l in (0..uses.len()).rev() {
        let u = &uses[l];
        if u.single.len() > MAX_ACCESSES { continue }
        let h = loops.header[l];
        let outside = |v: Value| { let i = of[v.0 as usize]; i == NONE || !loops.within(i, l as u32) };
        // Candidates, and whether to read them before the loop.
        let mut candidates: Vec<(Access, bool)> = vec![];
        for &v in &f.blocks[h as usize].nodes {
            let op = f.node(v).op;
            match op {
                Op::Load { .. } | Op::Store { .. } => candidates.extend(u.single.iter().position(|a| a.v == v).map(|k| {
                    // A store is enough unless the place is read before it, perhaps
                    // through another address, which is made in the loop.
                    let a = u.single[k];
                    (a, u.single[..=k].iter().any(|b| !b.store && b.block == a.block && mem::same(&b.place, &a.place)))
                })),
                Op::Copy { .. } => {}
                _ if op.has_effect(f.ty(v)) => break,
                _ => {}
            }
        }
        candidates.extend(u.single.iter().filter(|a| a.in_slot().is_some_and(|k| {
            used[used.partition_point(|u| u.0 < k)..].iter().take_while(|u| u.0 == k).any(|u| u.1 != h && dom.dominates(u.1 as usize, h as usize))
        })).map(|&a| (a, true)));
        candidates.extend(u.single.iter().filter(|a| slots.lasts(&a.place)).map(|&a| (a, true)));
        let mut chosen: Vec<(Access, bool, bool)> = vec![];
        for (a, read) in candidates {
            if done[a.v.0 as usize] || !outside(a.addr) || matches!(a.place.base, Base::Text(_)) || chosen.iter().any(|c| mem::same(&c.0.place, &a.place)) || chosen.len() >= MOST { continue }
            let same = |b: &Access| b.ty == a.ty && mem::same(&b.place, &a.place);
            // Where a panic may be looked at, memory is kept as it is, and only the reads go away.
            let stays = u.other.iter().any(|w| w.0.hits(&a.place, &slots));
            if stays && (!cleanup || u.other.iter().any(|w| w.1 && w.0.hits(&a.place, &slots)) || !u.single.iter().any(|b| !b.store && same(b))) { continue }
            // A load does not see stores of another type, but the order of stores matters.
            if u.single.iter().any(|b| !same(b) && if b.store { mem::overlap(&b.place, &a.place, &slots) } else { Write::At(a.place.of_type(a.ty)).hits(&b.place.of_type(b.ty), &slots) }) { continue }
            let stores: Vec<u32> = u.single.iter().filter(|b| b.store && same(b)).map(|b| b.block).collect();
            let written = |e: u32| stores.iter().any(|&s| dom.dominates(s as usize, e as usize / 2));
            if stores.is_empty() || !stays && !matches!(a.place.base, Base::Slot(_)) && !slots.lasts(&a.place) && !u.exits.iter().all(|&e| written(e)) { continue }
            chosen.push((a, read, stays));
        }
        for (a, read, stays) in chosen {
            let node = |f: &mut Func, op: Op, ty: Ty| { f.nodes.push(Node { op, ty }); Value(f.nodes.len() as u32 - 1) };
            let size = a.ty.size();
            f.slots.push(Slot { size, align: size });
            let slot = node(f, Op::SlotAddr(SlotId(f.slots.len() as u32 - 1)), Ty::Usize);
            first.push(slot);
            for b in uses[l].single.iter().filter(|b| b.ty == a.ty && mem::same(&b.place, &a.place)) {
                done[b.v.0 as usize] = true;
                if stays && let Op::Store { a, .. } = f.nodes[b.v.0 as usize].op {
                    both.push((b.block, b.v, node(f, Op::Store { addr: slot, off: 0, a }, Ty::Unit)));
                    continue
                }
                match &mut f.nodes[b.v.0 as usize].op { Op::Load { addr, off } | Op::Store { addr, off, .. } => (*addr, *off) = (slot, 0), _ => {} }
            }
            let Access { addr, off, ty, .. } = a;
            let mut moved = |f: &mut Func, e: u32, enter: bool, from: (Value, i32), to: (Value, i32)| {
                let v = node(f, Op::Load { addr: from.0, off: from.1 }, ty);
                let s = node(f, Op::Store { addr: to.0, off: to.1, a: v }, Ty::Unit);
                let at = on_edge.iter().position(|x| x.0 == e).unwrap_or_else(|| { on_edge.push((e, [vec![], vec![]])); on_edge.len() - 1 });
                on_edge[at].1[enter as usize].extend([v, s]);
            };
            if read { for &e in preds.of(h as usize).iter().filter(|&&e| !loops.within(loops.of[e as usize / 2], l as u32)) { moved(f, e, true, (addr, off), (slot, 0)) } }
            if !stays { for &e in &uses[l].exits { moved(f, e, false, (slot, 0), (addr, off)) } }
        }
    }
    if first.is_empty() { return false }
    for (b, v, new) in both {
        let nodes = &mut f.blocks[b as usize].nodes;
        if let Some(i) = nodes.iter().position(|x| *x == v) { nodes.insert(i + 1, new) }
    }
    for (e, [mut nodes, mut enter]) in on_edge {
        nodes.append(&mut enter);
        let new = BlockId(f.blocks.len() as u32);
        let Some(edge) = edges_mut(&mut f.blocks[e as usize / 2].term).nth(e as usize % 2) else { continue };
        let old = std::mem::replace(edge, Edge { to: new, args: vec![] });
        f.blocks.push(Block { params: vec![], nodes, term: Term::Jump(old), loop_depth: 0 });
    }
    f.blocks[0].nodes.splice(0..0, first);
    reorder(f);
    true
}
