//! What is put together in a slot and then copied goes to its place right away: a result that a
//! function only passes on, above all. The slot becomes a part of the place that it is copied to,
//! which is another slot or the one where the function's own result goes (`Promise::out`).
//!
//! For that the two must not be in use at the same time. It is enough if, byte by byte, no write
//! to the place is followed by a use of the slot, on any way including those around loops. Only
//! the copy itself may be followed by reads. What was in the place before, nobody asks for.
//!
//! Copies of what was never written go away here too. They come from variants of an enum that a
//! branch has ruled out. So do writes to such a slot that nothing reads.
use crate::cfg::*;
use crate::mem::Lent;
use pon_ir::{BinOp, CFn, Pos, SlotId, Ty};
use pon_ssa::{Func, Loc, Node, Op, Value};

/// Blocks and accesses looked at, over all copies: keeps the time in proportion to the function.
const MIN_WORK: usize = 1 << 16;

/// Of the bytes from `lo` to before `hi` of an object: a slot, or the result after the slots.
#[derive(Clone, Copy)]
struct Access { of: u32, block: u32, at: u32, node: Value, lo: i64, hi: i64, writes: bool }
#[derive(Clone, Copy)]
struct Move { node: Value, block: u32, at: u32, from: u32, to: u32, by: i64, align: u32 }

struct Uses { list: Vec<Access>, good: Vec<bool> }
impl Uses {
    fn escape(&mut self, at: (u32, Option<i64>)) { if at.0 != NONE { self.good[at.0 as usize] = false } }
}

/// The blocks from whose start control can get to one of the `given` ones, those included.
fn before(f: &Func, preds: &Preds, given: impl Iterator<Item = u32>) -> Vec<bool> {
    let mut seen = vec![false; f.blocks.len()];
    let mut work: Vec<u32> = given.collect();
    while let Some(b) = work.pop() {
        if !std::mem::replace(&mut seen[b as usize], true) { work.extend(preds.of(b as usize).iter().map(|e| e / 2)) }
    }
    seen
}
/// The blocks to whose end control can get from one of the `given` ones, those included.
fn after(f: &Func, given: impl Iterator<Item = u32>) -> Vec<bool> {
    let mut seen = vec![false; f.blocks.len()];
    let mut work: Vec<u32> = given.collect();
    while let Some(b) = work.pop() {
        if !std::mem::replace(&mut seen[b as usize], true) { work.extend(f.blocks[b as usize].term.edges().map(|e| e.to.0)) }
    }
    seen
}

/// Returns whether anything changed.
pub fn settle(f: &mut Func, lent: &[Lent]) -> bool {
    let slot = |v: Value| match f.node(v).op { Op::SlotAddr(_) => true, Op::Bin { a, .. } => matches!(f.node(a).op, Op::SlotAddr(_)), _ => false };
    if f.slots.is_empty() || !f.blocks.iter().flat_map(|b| &b.nodes).any(|&v| match f.node(v).op { Op::Copy { from, .. } => slot(from), Op::Store { addr, .. } => slot(addr), _ => false }) { return false }
    let count = f.slots.len() as u32;
    let result = f.promises.iter().find(|p| p.out).map(|p| (f.blocks[0].params[p.param as usize], p.size));
    // The object that each value points into, and where, if that is known.
    let mut of = vec![(NONE, None); f.nodes.len()];
    if let Some((v, _)) = result { of[v.0 as usize] = (count, Some(0)) }
    let mut uses = Uses { list: vec![], good: vec![true; count as usize + 1] };
    let mut moves: Vec<Move> = vec![];
    for (b, bl) in f.blocks.iter().enumerate() {
        for (i, &v) in bl.nodes.iter().enumerate() {
            let touch = |uses: &mut Uses, a: Value, off: i64, size: Option<u32>, writes: bool| {
                let (o, at) = of[a.0 as usize];
                if o == NONE { return }
                let (lo, hi) = match (at, size) { (Some(at), Some(n)) => (at + off, at + off + n as i64), _ => (i64::MIN, i64::MAX) };
                uses.list.push(Access { of: o, block: b as u32, at: i as u32, node: v, lo, hi, writes });
            };
            let op = f.node(v).op;
            match op {
                Op::SlotAddr(s) => of[v.0 as usize] = (s.0, Some(0)),
                Op::Bin { op: op @ (BinOp::Add | BinOp::Sub), a, b, .. } if (of[a.0 as usize].0 != NONE) != (of[b.0 as usize].0 != NONE) => {
                    let (p, k) = if of[a.0 as usize].0 != NONE { (of[a.0 as usize], b) } else { (of[b.0 as usize], a) };
                    if k == a && op == BinOp::Sub { uses.escape(p); continue }
                    let k = match f.node(k).op { Op::Const(c) if op == BinOp::Add => i32::try_from(c as i64).ok(), Op::Const(c) => i32::try_from((c as i64).wrapping_neg()).ok(), _ => None };
                    of[v.0 as usize] = (p.0, p.1.zip(k).and_then(|(p, k)| p.checked_add(k as i64)));
                }
                Op::Load { addr, off } => touch(&mut uses, addr, off as i64, Some(f.ty(v).size()), false),
                Op::Store { addr, off, a } => { uses.escape(of[a.0 as usize]); touch(&mut uses, addr, off as i64, Some(f.ty(a).size()), true) }
                Op::Copy { to, from, size, align } => {
                    touch(&mut uses, to, 0, Some(size), true);
                    touch(&mut uses, from, 0, Some(size), false);
                    if let ((to, Some(x)), (from, Some(y))) = (of[to.0 as usize], of[from.0 as usize]) && from < count {
                        moves.push(Move { node: v, block: b as u32, at: i as u32, from, to, by: x - y, align });
                    }
                }
                Op::PrintBytes { addr, len } | Op::PanicBytes { addr, len, .. } => { uses.escape(of[len.0 as usize]); touch(&mut uses, addr, 0, None, false) }
                Op::Call { callee, args, .. } => {
                    let kept = lent.iter().find(|l| l.sym == callee).map_or(!0, |l| l.kept);
                    for (i, &a) in f.args(args).iter().enumerate() { if i > 31 || kept >> i & 1 != 0 { uses.escape(of[a.0 as usize]) } else { touch(&mut uses, a, 0, None, true) } }
                }
                Op::CallC { f: CFn::Memcpy | CFn::Memmove | CFn::Memset | CFn::Memcmp, args } => for &a in f.args(args) { touch(&mut uses, a, 0, None, true) },
                op => op.operands(&f.pool, |u| uses.escape(of[u.0 as usize])),
            }
        }
        for_term(&bl.term, |u| uses.escape(of[u.0 as usize]));
    }
    let preds = Preds::new(f);
    let cost = f.blocks.len() + uses.list.len() + 1;
    let mut looks = MIN_WORK.max(8 * f.nodes.len()) / cost + 1;
    let mut look = || { looks = looks.saturating_sub(1); looks > 0 };
    // Copies that go away, and what became of each slot.
    let mut gone: Vec<Value> = vec![];
    let mut place: Vec<Option<(u32, i64)>> = vec![None; count as usize];
    // Writes that nothing reads go away as well: what was moved out of a slot is marked as gone there, and
    // what one variant of an enum has is not read where it is another.
    let only_writes = |a: &Access| a.writes && matches!(f.node(a.node).op, Op::Store { .. } | Op::Copy { .. });
    for a in uses.list.iter().filter(|a| a.of < count && uses.good[a.of as usize] && only_writes(a)) {
        if !look() { break }
        let reads = || uses.list.iter().filter(|r| r.of == a.of && !only_writes(r) && r.lo < a.hi && r.hi > a.lo);
        if reads().any(|r| r.block == a.block && r.at > a.at) { continue }
        if reads().next().is_some() {
            let used = before(f, &preds, reads().map(|r| r.block));
            if f.blocks[a.block as usize].term.edges().any(|e| used[e.to.0 as usize]) { continue }
        }
        gone.push(a.node);
    }
    for m in &moves {
        if !uses.good[m.from as usize] { continue }
        if !look() { break }
        let writes = || uses.list.iter().filter(|a| a.of == m.from && a.writes);
        let written = after(f, writes().flat_map(|a| f.blocks[a.block as usize].term.edges().map(|e| e.to.0)));
        if !written[m.block as usize] && !writes().any(|a| a.block == m.block && a.at < m.at) { gone.push(m.node) }
    }
    let forget = |gone: &[Value], uses: &mut Uses, moves: &mut Vec<Move>| {
        uses.list.retain(|a| !gone.contains(&a.node));
        moves.retain(|m| !gone.contains(&m.node));
    };
    if !gone.is_empty() { forget(&gone, &mut uses, &mut moves) }
    // The last copy comes first: into the place of `Ok(match .. { .. })` the results of all calls with `?` go as well,
    // while one of those that goes there alone would be in the way of it.
    moves.reverse();
    let mut next = 0;
    while let Some(&m) = moves.get(next) {
        next += 1;
        if m.from == m.to || m.from == count || !uses.good[m.from as usize] || !uses.good[m.to as usize] { continue }
        let slot = f.slots[m.from as usize];
        let room = if m.to == count { result.map_or(0, |r| r.1) } else { f.slots[m.to as usize].size } as i64;
        let end = m.by + slot.size as i64;
        if m.by < 0 || end > room || slot.align > m.align || m.by % slot.align as i64 != 0 || !look() || !free(f, &preds, &uses.list, &moves, m, end) { continue }
        place[m.from as usize] = Some((m.to, m.by));
        for a in uses.list.iter_mut().filter(|a| a.of == m.from) { (a.of, a.lo, a.hi) = (m.to, a.lo.saturating_add(m.by), a.hi.saturating_add(m.by)) }
        for x in &mut moves {
            if x.from == m.from { (x.from, x.by) = (m.to, x.by - m.by) }
            if x.to == m.from { (x.to, x.by) = (m.to, x.by + m.by) }
        }
        let old = gone.len();
        gone.extend(moves.iter().filter(|x| x.from == x.to && x.by == 0).map(|x| x.node));
        forget(&gone[old..], &mut uses, &mut moves);
        next = 0;
    }
    if gone.is_empty() { return false }
    let mut first = vec![];
    let mut rep = identity(f.nodes.len());
    let mut node = |f: &mut Func, op: Op| { f.nodes.push(Node { op, ty: Ty::Usize }); first.push(Value(f.nodes.len() as u32 - 1)); first[first.len() - 1] };
    for b in 0..f.blocks.len() {
        let mut nodes = std::mem::take(&mut f.blocks[b].nodes);
        nodes.retain(|v| !gone.contains(v));
        for &v in &nodes {
            let Op::SlotAddr(s) = f.node(v).op else { continue };
            let (mut to, mut by) = (s.0, 0);
            while to < count && let Some((next, more)) = place[to as usize] { (to, by) = (next, by + more) }
            if to == s.0 { continue }
            let base = match result { Some((v, _)) if to == count => v, _ => node(f, Op::SlotAddr(SlotId(to))) };
            if by == 0 { rep[v.0 as usize] = base; continue }
            let by = node(f, Op::Const(by as u64));
            f.nodes[v.0 as usize].op = Op::Bin { op: BinOp::Add, a: base, b: by, trap: false, loc: Loc { func: f.sym, pos: Pos::default() } };
        }
        f.blocks[b].nodes = nodes;
    }
    rep.extend((rep.len() as u32..f.nodes.len() as u32).map(Value));
    f.blocks[0].nodes.splice(0..0, first);
    rewrite(f, &rep);
    true
}

/// May the slot that `m` copies from be the bytes from `m.by` to before `end` of the other object?
fn free(f: &Func, preds: &Preds, list: &[Access], moves: &[Move], m: Move, end: i64) -> bool {
    list.iter().filter(|x| x.of == m.to && x.lo < end && x.hi > m.by).all(|x| {
        let copy = moves.iter().any(|c| c.node == x.node && (c.from, c.to, c.by) == (m.from, m.to, m.by));
        // What must not come later: uses of the same bytes, each of which is looked at for itself.
        let bad = || list.iter().filter(|a| a.of == m.from && a.lo < x.hi.saturating_sub(m.by) && a.hi > x.lo.saturating_sub(m.by) && (a.writes || !copy));
        if bad().any(|a| a.block == x.block && (a.at == x.at && !copy || a.at > x.at && x.writes)) { return false }
        if !x.writes || bad().next().is_none() { return true }
        let used = before(f, preds, bad().map(|a| a.block));
        !f.blocks[x.block as usize].term.edges().any(|e| used[e.to.0 as usize])
    })
}
