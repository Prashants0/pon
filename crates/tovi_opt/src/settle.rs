//! What is put together in a slot and then copied goes to its place right away: a result that a
//! function only passes on, above all. The slot becomes a part of the place that it is copied to,
//! which is another slot or the one where the function's own result goes (`Promise::out`).
//!
//! For that the two must not be in use at the same time. It is enough if, byte by byte, no write
//! to the place is followed by a use of the slot, on any way including those around loops. Only
//! the copy itself may be followed by reads. What was in the place before, nobody asks for.
//! Where that is not so, as in most loops, each write to one of the two is looked at: what was
//! written to the other one before must not be read later (`apart`).
//!
//! If a function panics that was given the place for its result, a part of it may be written, and
//! what was there is lost. Nobody can see that: the place is a slot whose address nobody else has,
//! and after a panic nothing of this function runs. A drop on that way would have to be an edge
//! that reads the slot, as any other use.
//!
//! A small struct is copied number by number. If all of a slot that a call was given goes to another place
//! like that, each of these stores is such a copy.
//!
//! Copies of what was never written go away here too. They come from variants of an enum that a
//! branch has ruled out. So do writes to such a slot that nothing reads.
use crate::cfg::*;
use crate::mem::Lent;
use tovi_ir::{BinOp, CFn, Pos, SlotId, Ty};
use tovi_ssa::{Func, Loc, Node, Op, Term, Value};

/// Blocks and accesses looked at, over all copies: keeps the time in proportion to the function.
const MIN_WORK: usize = 1 << 16;
/// Loads to look back over for the one that a store is of.
const MAX_PARTS: usize = 32;

/// Of the bytes from `lo` to before `hi` of an object: a slot, or the result after the slots.
#[derive(Clone, Copy)]
struct Access { of: u32, block: u32, at: u32, node: Value, lo: i64, hi: i64, reads: bool, writes: bool }
#[derive(Clone, Copy)]
struct Move { node: Value, block: u32, at: u32, from: u32, to: u32, by: i64, align: u32 }

/// A number that is loaded from a slot and stored elsewhere: the move, where in the block the load is, and the bytes in the slot.
struct Part { m: Move, load: u32, lo: i64, hi: i64 }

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
    let result = f.promises.iter().find(|p| p.out).map(|p| (f.blocks[0].params[p.param as usize], p.size));
    // Numbers that are loaded from a slot may go there one by one.
    if f.slots.is_empty() || !f.blocks.iter().flat_map(|b| &b.nodes).any(|&v| match f.node(v).op { Op::Copy { from: addr, .. } | Op::Store { addr, .. } => slot(addr), Op::Load { addr, .. } => result.is_some() && slot(addr), _ => false }) { return false }
    let count = f.slots.len() as u32;
    // The object that each value points into, and where, if that is known.
    let mut of = vec![(NONE, None); f.nodes.len()];
    if let Some((v, _)) = result { of[v.0 as usize] = (count, Some(0)) }
    let mut uses = Uses { list: vec![], good: vec![true; count as usize + 1] };
    let mut moves: Vec<Move> = vec![];
    let mut parts: Vec<Part> = vec![];
    // Slots that calls are given. All others may still go to registers, such as those that `carry` makes.
    let mut given = vec![false; count as usize + 1];
    // Those where a call puts its result.
    let mut results = vec![false; count as usize + 1];
    // Where the loads of the block are, last first.
    let mut loads: Vec<(Value, u32)> = vec![];
    for (b, bl) in f.blocks.iter().enumerate() {
        loads.clear();
        for (i, &v) in bl.nodes.iter().enumerate() {
            let touch = |uses: &mut Uses, a: Value, off: i64, size: Option<u32>, reads: bool, writes: bool| {
                let (o, at) = of[a.0 as usize];
                if o == NONE { return }
                let (lo, hi) = match (at, size) { (Some(at), Some(n)) => (at + off, at + off + n as i64), _ => (i64::MIN, i64::MAX) };
                uses.list.push(Access { of: o, block: b as u32, at: i as u32, node: v, lo, hi, reads: reads || writes && lo == i64::MIN, writes });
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
                Op::Load { addr, off } => { if of[addr.0 as usize].0 < count { loads.push((v, i as u32)) } touch(&mut uses, addr, off as i64, Some(f.ty(v).size()), true, false) }
                Op::Store { addr, off, a } => {
                    uses.escape(of[a.0 as usize]);
                    touch(&mut uses, addr, off as i64, Some(f.ty(a).size()), false, true);
                    if let Op::Load { addr: s, off: at } = f.node(a).op && let ((to, Some(x)), (from, Some(y))) = (of[addr.0 as usize], of[s.0 as usize]) && from < count && to != from
                        && let Some(&(_, load)) = loads.iter().rev().take(MAX_PARTS).find(|l| l.0 == a) {
                        let (size, lo) = (f.ty(a).size(), y + at as i64);
                        parts.push(Part { m: Move { node: v, block: b as u32, at: i as u32, from, to, by: x + off as i64 - lo, align: size }, load, lo, hi: lo + size as i64 });
                    }
                }
                Op::Copy { to, from, size, align } => {
                    touch(&mut uses, to, 0, Some(size), false, true);
                    touch(&mut uses, from, 0, Some(size), true, false);
                    if let ((to, Some(x)), (from, Some(y))) = (of[to.0 as usize], of[from.0 as usize]) && from < count {
                        moves.push(Move { node: v, block: b as u32, at: i as u32, from, to, by: x - y, align });
                    }
                }
                Op::PrintBytes { addr, len } | Op::PanicBytes { addr, len, .. } => { uses.escape(of[len.0 as usize]); touch(&mut uses, addr, 0, None, true, false) }
                Op::Call { callee, args, .. } => {
                    let lent = lent.iter().find(|l| l.sym == callee);
                    for (i, &a) in f.args(args).iter().enumerate() {
                        if of[a.0 as usize].0 != NONE { given[of[a.0 as usize].0 as usize] = true }
                        let Some(l) = lent.filter(|l| i < 32 && l.kept >> i & 1 == 0) else { uses.escape(of[a.0 as usize]); continue };
                        // The whole slot is what the function promises not to change.
                        let whole = |size: u32| matches!(f.node(a).op, Op::SlotAddr(s) if f.slots[s.0 as usize].size <= size);
                        if let Some((_, size)) = l.out.filter(|p| p.0 as usize == i) {
                            if of[a.0 as usize].0 != NONE { results[of[a.0 as usize].0 as usize] = true }
                            touch(&mut uses, a, 0, Some(size), false, true)
                        }
                        else { touch(&mut uses, a, 0, None, true, !l.fixed.iter().any(|p| p.0 as usize == i && whole(p.1))) }
                    }
                }
                Op::CallC { f: CFn::Memcpy | CFn::Memmove | CFn::Memset | CFn::Memcmp, args } => for &a in f.args(args) { touch(&mut uses, a, 0, None, true, true) },
                op => op.operands(&f.pool, |u| uses.escape(of[u.0 as usize])),
            }
        }
        for_term(&bl.term, |u| uses.escape(of[u.0 as usize]));
    }
    parts.retain(|p| given[p.m.from as usize]);
    if !parts.is_empty() { whole(f, parts, &mut uses, &mut moves) }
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
    // The parts of one copy have the same answer.
    let mut last = None;
    while let Some(&m) = moves.get(next) {
        next += 1;
        if m.from == m.to || m.from == count || !uses.good[m.from as usize] || !uses.good[m.to as usize] { continue }
        if last.replace((m.from, m.to, m.by, m.align)) == Some((m.from, m.to, m.by, m.align)) { continue }
        let slot = f.slots[m.from as usize];
        let room = if m.to == count { result.map_or(0, |r| r.1) } else { f.slots[m.to as usize].size } as i64;
        let end = m.by + slot.size as i64;
        if m.by < 0 || end > room || slot.align > m.align || m.by % slot.align as i64 != 0 || !look() || !free(f, &preds, &uses.list, &moves, m, end) && !(results[m.from as usize] && look() && apart(f, &preds, &uses.list, &moves, m, end)) { continue }
        place[m.from as usize] = Some((m.to, m.by));
        results[m.to as usize] |= results[m.from as usize];
        for a in uses.list.iter_mut().filter(|a| a.of == m.from) { (a.of, a.lo, a.hi) = (m.to, a.lo.saturating_add(m.by), a.hi.saturating_add(m.by)) }
        for x in &mut moves {
            if x.from == m.from { (x.from, x.by) = (m.to, x.by - m.by) }
            if x.to == m.from { (x.to, x.by) = (m.to, x.by + m.by) }
        }
        let old = gone.len();
        gone.extend(moves.iter().filter(|x| x.from == x.to && x.by == 0).map(|x| x.node));
        forget(&gone[old..], &mut uses, &mut moves);
        (next, last) = (0, None);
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

/// Those parts that together are copies of whole slots count as moves.
fn whole(f: &Func, mut parts: Vec<Part>, uses: &mut Uses, moves: &mut Vec<Move>) {
    let old = moves.len();
    let key = |p: &Part| (p.m.block, p.m.from, p.m.to, p.m.by);
    parts.sort_by_key(|p| (key(p), p.m.at));
    let mut at = 0;
    while at < parts.len() {
        let (first, size) = (key(&parts[at]), f.slots[parts[at].m.from as usize].size as i64);
        // As many as the slot has room for, one after the other.
        let mut sum = 0;
        let n = parts[at..].iter().take_while(|p| { let more = sum < size && key(p) == first; sum += p.hi - p.lo; more }).count();
        let g = &mut parts[at..at + n];
        at += 1;
        g.sort_by_key(|p| p.lo);
        let good = g[0].lo == 0 && g[n - 1].hi == size && g.windows(2).all(|w| w[0].hi == w[1].lo)
            // The slot is still the same when its numbers are stored.
            && {
                let (load, store) = (g.iter().map(|p| p.load).min().unwrap(), g.iter().map(|p| p.m.at).max().unwrap());
                let from = uses.list.partition_point(|a| (a.block, a.at) < (first.0, load));
                !uses.list[from..].iter().take_while(|a| a.block == first.0 && a.at <= store).any(|a| a.of == first.1 && a.writes)
            };
        if !good { g.sort_by_key(|p| p.m.at); continue }
        moves.extend(g.iter().map(|p| p.m));
        at += n - 1;
    }
    if moves.len() == old { return }
    // They have to stay so whatever else goes there.
    parts.retain(|p| moves[old..].iter().any(|m| m.node == p.m.node));
    uses.list.extend(parts.iter().map(|p| Access { of: p.m.from, block: p.m.block, at: p.m.at, node: p.m.node, lo: p.lo, hi: p.hi, reads: true, writes: false }));
    uses.list.sort_by_key(|a| (a.block, a.at));
    moves.sort_by_key(|m| (m.block, m.at));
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

/// As `free`, but exactly: at each write to one of the two, is what was written to the other one before read later?
/// The copy itself changes nothing, and until one of them is written again both are the same.
fn apart(f: &Func, preds: &Preds, list: &[Access], moves: &[Move], m: Move, end: i64) -> bool {
    let copy = |x: &Access| moves.iter().any(|c| c.node == x.node && (c.from, c.to, c.by) == (m.from, m.to, m.by));
    // The object, the other one, how far that is from here, and the bytes of this one
    let sides = [(m.from, m.to, m.by, 0, end - m.by), (m.to, m.from, -m.by, m.by, end)];
    // A call may write one before it reads the other, and may compare their addresses.
    let beside = |i: usize, of: u32| {
        let same = |a: &&Access| (a.block, a.at) == (list[i].block, list[i].at);
        list[i + 1..].iter().take_while(same).chain(list[..i].iter().rev().take_while(same)).any(|a| a.of == of)
    };
    // What each side does with these bytes
    let mut does: [Vec<&Access>; 2] = [vec![], vec![]];
    for (i, x) in list.iter().enumerate() {
        for (k, &(of, other, _, first, last)) in sides.iter().enumerate() {
            if x.of != of || x.lo >= last || x.hi <= first { continue }
            if beside(i, other) && !copy(x) { return false }
            does[k].push(x);
        }
    }
    // Where the accesses of each block begin. They are in order.
    let mut start = vec![list.len() as u32; f.blocks.len() + 1];
    for (i, a) in list.iter().enumerate().rev() { start[a.block as usize] = i as u32 }
    for b in (0..f.blocks.len()).rev() { start[b] = start[b].min(start[b + 1]) }
    let ends = |b: usize| matches!(f.blocks[b].term, Term::Return(_));
    // Is a byte from `lo` to before `hi` of an object read after this place, before it is written again?
    let mut seen = vec![0u128; f.blocks.len()];
    let mut touched: Vec<usize> = vec![];
    let mut work = vec![];
    let mut live = |of: u32, lo: i64, hi: i64, x: &Access| {
        // A bit for each byte, or for several if there are too many. What is written counts if that is all of them.
        let unit = (hi - lo + 127) / 128;
        let bits = |lo: i64, hi: i64| if lo >= hi { 0 } else { (u128::MAX >> (128 - (hi - lo))) << lo };
        for b in touched.drain(..) { seen[b] = 0 }
        work.clear();
        work.push((x.block as usize, x.at as i64, bits(0, (hi - lo + unit - 1) / unit)));
        while let Some((b, at, mut left)) = work.pop() {
            // Written by the node at hand, which reads first.
            let mut now = (NONE, 0);
            for a in list[start[b] as usize..start[b + 1] as usize].iter().filter(|a| a.of == of && a.at as i64 > at && a.lo < hi && a.hi > lo) {
                if now.0 != a.at { left &= !now.1; now = (a.at, 0) }
                let (from, to) = (a.lo.max(lo) - lo, a.hi.min(hi) - lo);
                if a.reads && left & bits(from / unit, (to + unit - 1) / unit) != 0 { return true }
                if a.writes && !a.reads { now.1 |= bits((from + unit - 1) / unit, if a.hi >= hi { (to + unit - 1) / unit } else { to / unit }) }
            }
            left &= !now.1;
            if left == 0 { continue }
            // The caller reads the result.
            if of as usize == f.slots.len() && ends(b) { return true }
            for e in f.blocks[b].term.edges() {
                let new = left & !seen[e.to.0 as usize];
                if new != 0 { seen[e.to.0 as usize] |= new; touched.push(e.to.0 as usize); work.push((e.to.0 as usize, -1, new)) }
            }
        }
        false
    };
    sides.iter().enumerate().all(|(k, &(_, other, by, first, last))| {
        does[k].iter().all(|&x| {
            let (lo, hi) = (x.lo.max(first) + by, x.hi.min(last) + by);
            if !x.writes || copy(x) { return true }
            let mut written = does[1 - k].iter().filter(|a| a.writes && a.lo < hi && a.hi > lo).peekable();
            if written.peek().is_none() || !live(other, lo, hi, x) { return true }
            let way = before(f, preds, std::iter::once(x.block));
            !written.any(|a| a.block == x.block && a.at < x.at || f.blocks[a.block as usize].term.edges().any(|e| way[e.to.0 as usize]))
        })
    })
}
