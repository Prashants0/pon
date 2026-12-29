//! Move computations whose operands do not change out of loops.
//!
//! An operation that can panic moves only from the loop's first block, and
//! only when nothing before it in that block has an effect and stays behind:
//! then it was the first thing the loop did anyway. An unchecked division
//! follows the same rule, because what proved it safe may be such an effect.
//! So does a read of memory, which nothing in the loop may write; but it can
//! pass effects that always let the program go on, such as other writes. Reads
//! of a promised place need not be the first thing: it is there all the time.
use crate::cfg::*;
use crate::mem::{self, Checked, Lent, Slots, Writes};
use crate::walk::Range;
use pon_ir::{BinOp, FloatOp, Ty};
use pon_ssa::{Block, BlockId, Edge, Func, Op, Term, Value};
use pon_ssa::interp::wide;

/// Values that may stay in registers through a loop: about what is left of 28
/// after the loop's own work, and of the 10 that survive a call.
const ROOM: u32 = 20;
const ROOM_WITH_CALLS: u32 = 8;
/// More for operations that take longer than a load.
const EXTRA: u32 = 4;

#[derive(PartialEq)]
enum Kind { Stay, Free, First, Read }

fn kind(f: &Func, v: Value) -> Kind {
    let n = f.node(v);
    match n.op {
        Op::Param | Op::Store { .. } | Op::Copy { .. } => Kind::Stay,
        // Too slow to do in vain.
        Op::CallC { f, .. } if f.is_pure() => Kind::First,
        Op::Bin { op: BinOp::Rem, .. } if n.ty.is_float() => Kind::First,
        _ if mem::is_call(&n.op, n.ty) => Kind::Stay,
        Op::Load { .. } => Kind::Read,
        Op::DivUnchecked { b, .. } | Op::RemUnchecked { b, .. } => match f.node(b).op {
            Op::Const(c) if c != 0 && wide(n.ty, c) != -1 => Kind::Free,
            _ => Kind::First,
        },
        op if op.has_effect(n.ty) => Kind::First,
        // A condition usually costs nothing next to its branch.
        _ if n.ty == Ty::Bool => Kind::Stay,
        _ => Kind::Free,
    }
}

/// Made again where it is used, so it needs no register.
fn remade(op: &Op) -> bool { matches!(op, Op::Const(_) | Op::SlotAddr(_) | Op::StrAddr(_) | Op::TableAddr(_) | Op::FnAddr(_)) }

/// Integers and decimals have registers of their own.
fn class(l: u32, ty: Ty) -> usize { l as usize * 2 + ty.is_float() as usize }

/// For each loop and class, how many values from outside it are used inside, plus its parameters.
fn pressure(f: &Func, loops: &Loops, of: &[u32]) -> Vec<u32> {
    let mut count = vec![0; loops.header.len() * 2];
    for (l, &h) in loops.header.iter().enumerate() { for &p in &f.blocks[h as usize].params { count[class(l as u32, f.ty(p))] += 1 } }
    let mut pairs: Vec<(u32, u32)> = vec![];
    for (b, bl) in f.blocks.iter().enumerate() {
        if loops.of[b] == NONE { continue }
        let mut used = |v: Value| {
            if remade(&f.node(v).op) { return }
            let mut l = loops.of[b];
            while l != NONE && !loops.within(of[v.0 as usize], l) { pairs.push((l, v.0)); l = loops.parent[l as usize] }
        };
        for &v in &bl.nodes { f.node(v).op.operands(&f.pool, &mut used) }
        if let Term::Branch { cond: v, .. } = bl.term { used(v) }
        for e in bl.term.edges() { e.args.iter().for_each(|&v| used(v)) }
    }
    pairs.sort_unstable();
    pairs.dedup();
    for (l, v) in pairs { count[class(l, f.nodes[v as usize].ty)] += 1 }
    count
}

/// What each loop writes, and what it takes to compare that with a place.
struct Memory { slots: Slots, writes: Vec<Writes> }
impl Memory {
    fn new(f: &Func, lent: &[Lent], loops: &Loops, range: &[Range]) -> Memory {
        let slots = Slots::all(f, lent);
        let own = mem::blocks(f, &slots, lent, |v| limits(range, v));
        let mut writes = vec![Writes::default(); loops.header.len()];
        for (b, own) in own.iter().enumerate() {
            let mut l = loops.of[b];
            while l != NONE { for &w in &own.list { writes[l as usize].add(w, &slots) } l = loops.parent[l as usize] }
        }
        Memory { slots, writes }
    }
}
pub fn limits(range: &[Range], v: Value) -> Option<(i64, i64)> { range.get(v.0 as usize)?.small() }

/// Returns whether anything moved. `range` may be shorter than the list of nodes.
/// `again` gets nodes that would do the same at every turn of an innermost
/// loop, but had to stay because of what comes before them.
pub fn hoist(f: &mut Func, lent: &[Lent], range: &[Range], again: &mut Vec<Value>, layout: &mut Option<(Preds, Loops)>) -> bool {
    let n = f.blocks.len();
    if !f.blocks.iter().enumerate().any(|(b, bl)| bl.term.edges().any(|e| e.to.0 as usize <= b)) { return false }
    let preds = Preds::new(f);
    let dom = Dom::new(n, &preds);
    let loops = Loops::new(n, &preds, &dom);
    let count = loops.header.len();
    if count == 0 { return false }
    // The loop each value is computed in.
    let mut of = vec![NONE; f.nodes.len()];
    let mut calls = vec![false; count];
    let mut reads = false;
    for (b, bl) in f.blocks.iter().enumerate() {
        for v in bl.params.iter().chain(&bl.nodes) {
            of[v.0 as usize] = loops.of[b];
            reads |= loops.of[b] != NONE && matches!(f.node(*v).op, Op::Load { .. });
            if mem::is_call(&f.node(*v).op, f.ty(*v)) {
                let mut l = loops.of[b];
                while l != NONE && !std::mem::replace(&mut calls[l as usize], true) { l = loops.parent[l as usize] }
            }
        }
    }
    let mut held: Vec<u32> = vec![];
    let memory = reads.then(|| Memory::new(f, lent, &loops, range));
    let mut moved: Vec<Vec<Value>> = vec![vec![]; count];
    let mut any = false;
    // Is a block passed at every turn of its loop?
    let turns = |b: usize, l: u32| preds.of(loops.header[l as usize] as usize).iter().all(|&e| !loops.within(loops.of[e as usize / 2], l) || dom.dominates(b, e as usize / 2));
    // What two parts of a loop have in common is found once both are before it.
    let mut rep: Vec<Value> = vec![];
    for b in 0..n {
        let inner = loops.of[b];
        if inner == NONE { continue }
        let header = loops.header[inner as usize] as usize == b;
        // By any effect, and by one that may end the program.
        let (mut blocked, mut guarded) = (false, false);
        let mut checked = Checked::default();
        let mut nodes = std::mem::take(&mut f.blocks[b].nodes);
        nodes.retain(|&v| {
            if !rep.is_empty() { map_operands(&mut f.nodes[v.0 as usize].op, &mut f.pool, |v| resolve(&rep, v)) }
            let k = kind(f, v);
            let op = f.node(v).op;
            let (mut to, mut l) = (NONE, inner);
            checked.pass(f, &op);
            let place = match (op, &memory) {
                (Op::Load { addr, off }, Some(m)) => Some((mem::place(f, &m.slots, addr, off as i64, f.ty(v).size() as u64, |v| checked.range(f, v).or(limits(range, v))).of_type(f.ty(v)), m)),
                _ => None,
            };
            let first = header && match k { Kind::First => !blocked, Kind::Read => !guarded, _ => false };
            // A promised place can be read at any time.
            let always = k == Kind::Free || place.as_ref().is_some_and(|(p, m)| m.slots.lasts(p));
            while l != NONE && (always || first && l == inner) {
                let mut fixed = true;
                op.operands(&f.pool, |u| fixed &= !loops.within(of[u.0 as usize], l));
                if !fixed || place.as_ref().is_some_and(|(p, m)| m.writes[l as usize].hits(p, &m.slots)) { break }
                if !remade(&op) {
                    if held.is_empty() { held = pressure(f, &loops, &of) }
                    let slow = matches!(op, Op::Bin { op: BinOp::Mul | BinOp::Div | BinOp::Rem, .. } | Op::MulHi { .. } | Op::DivUnchecked { .. } | Op::RemUnchecked { .. }
                        | Op::Float { op: FloatOp::Sqrt, .. } | Op::CallC { .. } | Op::Load { .. });
                    let room = if calls[l as usize] { ROOM_WITH_CALLS } else { ROOM } + if slow { EXTRA } else { 0 };
                    let held = &mut held[class(l, f.ty(v))];
                    if *held >= room { break }
                    *held += 1;
                }
                to = l;
                l = loops.parent[l as usize];
            }
            if to == NONE {
                if !always && !first && matches!(k, Kind::First | Kind::Read) && turns(b, inner) {
                    let mut fixed = true;
                    op.operands(&f.pool, |u| fixed &= !loops.within(of[u.0 as usize], inner));
                    if fixed && !place.as_ref().is_some_and(|(p, m)| m.writes[inner as usize].hits(p, &m.slots)) { again.push(v) }
                }
                let effect = op.has_effect(f.ty(v));
                blocked |= effect;
                guarded |= effect && !matches!(op, Op::Store { .. } | Op::Copy { .. } | Op::PrintStr(_) | Op::PrintVal(_) | Op::PrintFixed { .. } | Op::PrintBytes { .. } | Op::Format { .. } | Op::FormatFixed { .. });
                return true;
            }
            any = true;
            if let Some(&same) = moved[to as usize].iter().rev().take(32).find(|&&u| f.node(u) == f.node(v)) {
                if rep.is_empty() { rep = identity(f.nodes.len()) }
                rep[v.0 as usize] = same;
                return false;
            }
            of[v.0 as usize] = loops.parent[to as usize];
            moved[to as usize].push(v);
            false
        });
        f.blocks[b].nodes = nodes;
    }
    if !any { *layout = Some((preds, loops)); return false }
    if !rep.is_empty() { rewrite(f, &rep) }
    for (l, nodes) in moved.into_iter().enumerate() {
        if nodes.is_empty() { continue }
        let h = loops.header[l];
        let enter: Vec<u32> = preds.of(h as usize).iter().copied().filter(|&e| !loops.within(loops.of[e as usize / 2], l as u32)).collect();
        if let [e] = enter[..] && matches!(f.blocks[e as usize / 2].term, Term::Jump(_)) {
            f.blocks[e as usize / 2].nodes.extend(nodes);
            continue;
        }
        // A new block before the loop.
        let new = BlockId(f.blocks.len() as u32);
        let mut params = vec![];
        let mut args = vec![];
        if let [e] = enter[..] {
            for x in edges_mut(&mut f.blocks[e as usize / 2].term).skip(e as usize % 2).take(1) {
                args = std::mem::take(&mut x.args);
                x.to = new;
            }
        } else {
            for i in 0..f.blocks[h as usize].params.len() {
                let node = *f.node(f.blocks[h as usize].params[i]);
                f.nodes.push(node);
                params.push(Value(f.nodes.len() as u32 - 1));
            }
            args = params.clone();
            for e in enter {
                for x in edges_mut(&mut f.blocks[e as usize / 2].term).skip(e as usize % 2).take(1) { x.to = new }
            }
        }
        f.blocks.push(Block { params, nodes, term: Term::Jump(Edge { to: BlockId(h), args }), loop_depth: 0 });
    }
    reorder(f);
    true
}
