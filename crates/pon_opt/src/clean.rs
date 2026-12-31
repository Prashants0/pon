//! Dead code and control-flow cleanup.
use crate::cfg::*;
use crate::mem::{self, Checked, Index, Lent, Place, Slots, pointee};
use pon_ir::BinOp;
use pon_ssa::{Edge, Func, Op, Term, Value};
use std::cell::Cell;

#[derive(Default)]
struct DeadScratch {
    home: Vec<(u32, u32)>,
    live: Vec<bool>,
    work: Vec<Value>,
    of: Vec<u32>,
}

#[derive(Default)]
struct ControlScratch {
    uses: Vec<u32>,
    count: Vec<u32>,
    loops: Vec<bool>,
    empty: Vec<bool>,
}

#[derive(Default)]
struct SoonScratch {
    uses: Vec<u8>,
    /// Where each value of the block stands.
    at: Vec<u32>,
    /// Behind which place each one goes, and from where.
    moved: Vec<(u32, u32)>,
    gone: Vec<bool>,
}

thread_local! {
    static SOON: Cell<Option<Box<SoonScratch>>> = const { Cell::new(None) };
    static CONTROL: Cell<Option<Box<ControlScratch>>> = const { Cell::new(None) };
    static DEAD: Cell<Option<Box<DeadScratch>>> = const { Cell::new(None) };
}

/// Replace parameters for which all ways bring the same value, or the parameter itself. `thread::states` makes such ones for
/// all that goes unchanged around a new inner loop. Returns whether there were any: they are still there, but nobody needs them.
pub fn still(f: &mut Func) -> bool {
    let preds = Preds::new(f);
    let mut rep = identity(f.nodes.len());
    let mut any = false;
    loop {
        let mut again = false;
        for (b, bl) in f.blocks.iter().enumerate().skip(1) {
            for (i, &p) in bl.params.iter().enumerate() {
                if rep[p.0 as usize] != p { continue }
                let mut others = preds.of(b).iter().map(|&e| resolve(&rep, edge(f, e).args[i])).filter(|&v| v != p);
                let Some(v) = others.next() else { continue };
                if others.all(|x| x == v) { rep[p.0 as usize] = v; again = true }
            }
        }
        if !again { break }
        any = true;
    }
    if any { rewrite(f, &rep) }
    recycle(rep);
    any
}

/// Remove everything that has no effect and is not used by anything that has,
/// including values that only feed themselves around a loop, and writes to
/// slots that nothing reads.
pub fn dead(f: &mut Func) {
    let mut s = DEAD.take().unwrap_or_default();
    let has_params = f.blocks.iter().skip(1).any(|b| !b.params.is_empty());
    let preds = has_params.then(|| Preds::new(f));
    let n = f.nodes.len();
    if has_params {
        s.home.clear();
        s.home.resize(n, (NONE, 0u32));
        for (b, bl) in f.blocks.iter().enumerate() {
            for (i, p) in bl.params.iter().enumerate() { s.home[p.0 as usize] = (b as u32, i as u32) }
        }
    }
    s.live.clear();
    s.live.resize(n, false);
    s.work.clear();
    let mark = |v: Value, live: &mut [bool], work: &mut Vec<Value>| if !std::mem::replace(&mut live[v.0 as usize], true) { work.push(v) };
    // Writes to each slot, which matter once its address is used for anything
    // else. A write that belongs to no single slot matters at once, and with
    // it all slots whose addresses go into it.
    let mut writes: Vec<Vec<Value>> = if f.slots.is_empty() { vec![] } else { vec![vec![]; f.slots.len()] };
    s.of.clear();
    if !f.slots.is_empty() { s.of.resize(n, NONE); }
    for bl in &f.blocks {
        for &v in &bl.nodes {
            let op = f.node(v).op;
            if !s.of.is_empty() {
                s.of[v.0 as usize] = pointee(&op, &s.of);
                if let Op::Store { addr: to, .. } | Op::Copy { to, .. } = op && s.of[to.0 as usize] != NONE { writes[s.of[to.0 as usize] as usize].push(v); continue }
            }
            if op.has_effect(f.ty(v)) { mark(v, &mut s.live, &mut s.work) }
        }
        if let Term::Branch { cond: v, .. } | Term::Return(Some(v)) = bl.term { mark(v, &mut s.live, &mut s.work) }
    }
    while let Some(v) = s.work.pop() {
        let (b, i) = if has_params { s.home[v.0 as usize] } else { (NONE, 0) };
        if b == NONE {
            if !writes.is_empty() && let Op::SlotAddr(sl) = f.node(v).op {
                for w in std::mem::take(&mut writes[sl.0 as usize]) { mark(w, &mut s.live, &mut s.work) }
            }
            f.node(v).op.operands(&f.pool, |u| mark(u, &mut s.live, &mut s.work));
        } else if b > 0 {
            for &e in preds.as_ref().unwrap().of(b as usize) { mark(edge(f, e).args[i as usize], &mut s.live, &mut s.work) }
        }
    }
    for b in 0..f.blocks.len() {
        f.blocks[b].nodes.retain(|v| s.live[v.0 as usize]);
        if !has_params || b == 0 || f.blocks[b].params.iter().all(|v| s.live[v.0 as usize]) { continue }
        let params = std::mem::take(&mut f.blocks[b].params);
        for &e in preds.as_ref().unwrap().of(b) {
            let e = edges_mut(&mut f.blocks[e as usize / 2].term).nth(e as usize % 2);
            let mut i = 0;
            if let Some(e) = e { e.args.retain(|_| { i += 1; s.live[params[i - 1].0 as usize] }) }
        }
        f.blocks[b].params = params.into_iter().filter(|v| s.live[v.0 as usize]).collect();
    }
    DEAD.set(Some(s));
}

/// Take away what says that a value is an address or a length: no pass after this asks.
pub fn unmark(f: &mut Func) {
    let mark = |f: &Func, v: Value| crate::walk::marked(f, f.node(v).op, f.ty(v));
    if !f.blocks.iter().flat_map(|b| &b.nodes).any(|&v| mark(f, v).is_some()) { return }
    let mut rep = identity(f.nodes.len());
    for b in 0..f.blocks.len() {
        let mut nodes = std::mem::take(&mut f.blocks[b].nodes);
        nodes.retain(|&v| if let Some(a) = mark(f, v) { rep[v.0 as usize] = a; false } else { true });
        f.blocks[b].nodes = nodes;
    }
    rewrite(f, &rep);
    recycle(rep);
}
/// Move the operations on two values that nothing else needs up to where the second one of them is made: from there on one
/// register does for both. In `a || b || c || d` of conditions without branches, all four stand before the first `|`.
pub fn soon(f: &mut Func) -> bool {
    let candidate = |f: &Func, v: Value| match f.node(v).op {
        Op::Bin { op: BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::And | BinOp::Or | BinOp::Xor, a, b, trap: false, .. } if a != b => Some((a, b)),
        _ => None,
    };
    let mut s = SOON.take().unwrap_or_default();
    s.uses.clear();
    s.uses.resize(f.nodes.len(), 0u8);
    s.at.clear();
    s.at.resize(f.nodes.len(), NONE);
    for bl in &f.blocks {
        for &v in &bl.nodes { f.node(v).op.operands(&f.pool, |u| s.uses[u.0 as usize] = s.uses[u.0 as usize].saturating_add(1)) }
        for_term(&bl.term, |u| s.uses[u.0 as usize] = s.uses[u.0 as usize].saturating_add(1));
    }
    let mut changed = false;
    for b in 0..f.blocks.len() {
        s.moved.clear();
        for (i, &v) in f.blocks[b].nodes.iter().enumerate() {
            // A constant is no value to combine: with one, as many registers are in use after as before, and the operation
            // may stand between two loads that ARM64 does as one.
            if matches!(f.node(v).op, Op::Const(_)) { continue }
            s.at[v.0 as usize] = i as u32;
            let Some((x, y)) = candidate(f, v) else { continue };
            // Only what this block makes: the others are there for all of it.
            let (p, q) = (s.at[x.0 as usize], s.at[y.0 as usize]);
            if s.uses[x.0 as usize] != 1 || s.uses[y.0 as usize] != 1 || p == NONE || q == NONE { continue }
            let to = p.max(q);
            if to + 1 == i as u32 { continue }
            s.at[v.0 as usize] = to;
            s.moved.push((to, i as u32));
        }
        // Constants and what other blocks make have no place in the next one.
        for &v in &f.blocks[b].nodes { s.at[v.0 as usize] = NONE }
        if s.moved.is_empty() { continue }
        changed = true;
        // Those behind the same one stay in their order, and so behind what they use.
        s.moved.sort_unstable();
        let nodes = std::mem::take(&mut f.blocks[b].nodes);
        let mut out = Vec::with_capacity(nodes.len());
        s.gone.clear();
        s.gone.resize(nodes.len(), false);
        for m in &s.moved { s.gone[m.1 as usize] = true }
        let mut next = 0;
        for (i, &v) in nodes.iter().enumerate() {
            if !s.gone[i] { out.push(v) }
            while let Some(m) = s.moved.get(next) && m.0 == i as u32 { out.push(nodes[m.1 as usize]); next += 1; }
        }
        f.blocks[b].nodes = out;
    }
    SOON.set(Some(s));
    changed
}

/// How far `late` looks for what an address is made of.
const MAX_CHAIN: u32 = 8;

/// Read memory only behind the branch that asks for what is there. In `p.a == x && p.b == y` for a copy of a struct, both numbers
/// were read before the first test. A read only moves down, past no write and no call, and stays behind what checks its address, to a
/// block that is reached by this branch alone, and on from there. What is the same in all turns of a loop stays, as `hoist` can take that out.
pub fn late(f: &mut Func) -> bool {
    let is_read = |f: &Func, v: Value| matches!(f.node(v).op, Op::Load { .. });
    if !f.blocks.iter().any(|b| matches!(b.term, Term::Branch { .. }) && b.nodes.iter().any(|&v| is_read(f, v))) { return false }
    const MANY: u32 = NONE - 1;
    let n = f.blocks.len();
    // The only block that uses a value, how often it does, and the block that makes it.
    let (mut at, mut uses, mut home) = (vec![NONE; f.nodes.len()], vec![0u32; f.nodes.len()], vec![NONE; f.nodes.len()]);
    // The block that is the only way into one, or MANY.
    let mut from = vec![NONE; n];
    for (b, bl) in f.blocks.iter().enumerate() {
        let mut each = |v: Value| {
            let v = v.0 as usize;
            uses[v] += 1;
            at[v] = if at[v] == NONE || at[v] == b as u32 { b as u32 } else { MANY };
        };
        for &v in &bl.nodes { f.node(v).op.operands(&f.pool, &mut each) }
        for_term(&bl.term, each);
        for v in bl.params.iter().chain(&bl.nodes) { home[v.0 as usize] = b as u32 }
        for e in bl.term.edges() { let w = &mut from[e.to.0 as usize]; *w = if *w == NONE { b as u32 } else { MANY } }
    }
    let mut loops: Option<Loops> = None;
    let mut moved: Vec<Value> = vec![];
    let mut changed = false;
    for b in 0..n as u32 {
        let Term::Branch { then, els, .. } = &f.blocks[b as usize].term else { continue };
        let sides = [then.to.0, els.to.0];
        if !sides.iter().any(|&s| from[s as usize] == b) || !f.blocks[b as usize].nodes.iter().any(|&v| is_read(f, v)) { continue }
        // The side that leads to a block, if nothing else does. It moves on from there when it is the turn of that side.
        let side = |mut to: u32| {
            for _ in 0..MAX_CHAIN { if to >= MANY { return None } let up = from[to as usize]; if up == b { return Some(to) } to = up }
            None
        };
        let mut written = false;
        for i in (0..f.blocks[b as usize].nodes.len()).rev() {
            let v = f.blocks[b as usize].nodes[i];
            let op = f.node(v).op;
            written |= op.writes();
            let user = at[v.0 as usize];
            if user == b { continue }
            let Some(to) = side(user) else { continue };
            match op {
                Op::Load { addr, .. } if !written => {
                    let loops = loops.get_or_insert_with(|| { let preds = Preds::new(f); Loops::new(n, &preds, &Dom::new(n, &preds)) });
                    let l = loops.of[b as usize];
                    if l != NONE && !varies(f, &home, loops, l, addr, MAX_CHAIN) { continue }
                }
                // What was read as another type.
                Op::Cast(a) | Op::Bits(a) if uses[a.0 as usize] == 1 && is_read(f, a) && home[a.0 as usize] == b => at[a.0 as usize] = user,
                _ => continue,
            }
            home[v.0 as usize] = to;
            moved.push(v);
        }
        if moved.is_empty() { continue }
        changed = true;
        f.blocks[b as usize].nodes.retain(|v| home[v.0 as usize] == b);
        for s in sides {
            let mine: Vec<Value> = moved.iter().rev().copied().filter(|v| home[v.0 as usize] == s).collect();
            if !mine.is_empty() { f.blocks[s as usize].nodes.splice(0..0, mine); }
        }
        moved.clear();
    }
    changed
}
/// Does an address change from turn to turn of loop `l`? If it is not clear, it does not.
fn varies(f: &Func, home: &[u32], loops: &Loops, l: u32, v: Value, left: u32) -> bool {
    if left == 0 || !loops.within(loops.of[home[v.0 as usize] as usize], l) { return false }
    let op = f.node(v).op;
    if matches!(op, Op::Param | Op::Load { .. } | Op::Call { .. } | Op::CallAt { .. } | Op::CallC { .. }) { return true }
    let mut any = false;
    op.operands(&f.pool, |a| any |= varies(f, home, loops, l, a, left - 1));
    any
}

/// Remove writes that a later one in the same block covers, before anything can
/// read them. A panic in between does not matter, as nothing is read after it.
pub fn overwritten(f: &mut Func, lent: &[Lent]) {
    if !f.blocks.iter().any(|b| b.nodes.iter().filter(|&&v| matches!(f.node(v).op, Op::Store { .. } | Op::Copy { .. })).nth(1).is_some()) { return }
    let slots = Slots::all(f, lent);
    for b in 0..f.blocks.len() {
        let mut nodes = std::mem::take(&mut f.blocks[b].nodes);
        let mut later: Vec<Place> = vec![];
        let mut any = false;
        for v in nodes.iter_mut().rev() {
            let op = f.node(*v).op;
            // Without the ranges of indexes, which seldom matter here.
            let place = |addr: Value, off: i32, size: u32| mem::place(f, &slots, addr, off as i64, size as u64, |v| Checked::default().range(f, v));
            let to = match op {
                Op::Store { addr, off, a } => Some(place(addr, off, f.ty(a).size())),
                Op::Copy { to, size, .. } => Some(place(to, 0, size)),
                _ => None,
            };
            if let Some(p) = to {
                let covered = |w: &Place| w.base == p.base && w.index == p.index && w.index != Index::Other
                    && { let d = p.off.wrapping_sub(w.off); d >= 0 && (d as u64).saturating_add(p.size) <= w.size };
                if later.iter().any(covered) { *v = Value(NONE); any = true; continue }
                if later.len() < 16 { later.push(p) }
            }
            if !later.is_empty() { mem::touches(f, &slots, lent, &op, f.ty(*v), |_| None, |r, reads, _| if reads { later.retain(|w| !r.hits(w, &slots)) }) }
        }
        if any { nodes.retain(|v| v.0 != NONE) }
        f.blocks[b].nodes = nodes;
    }
}

/// Skip blocks that only pass control on, and join blocks that always follow
/// each other. Expects dead code to be gone.
pub fn control(f: &mut Func) {
    let n = f.blocks.len();
    if n == 1 { return }
    let mut scratch = CONTROL.take().unwrap_or_default();
    let ControlScratch { uses, count, loops, empty } = &mut *scratch;
    count.clear();
    count.resize(n, 0);
    loops.clear();
    loops.resize(n, false);
    empty.clear();
    empty.resize(n, false);
    uses.clear();
    for (b, bl) in f.blocks.iter().enumerate() {
        for e in bl.term.edges() { count[e.to.0 as usize] += 1; loops[e.to.0 as usize] |= e.to.0 as usize <= b }
    }
    // Blocks whose parameters are used nowhere else can be passed by.
    for b in 1..n {
        let bl = &f.blocks[b];
        if !bl.nodes.is_empty() || !matches!(bl.term, Term::Jump(_) | Term::Branch { .. }) { continue }
        if bl.params.is_empty() { empty[b] = true; continue }
        // Only empty blocks with parameters need whole-function use counts.
        if uses.is_empty() {
            uses.resize(f.nodes.len(), 0);
            for block in &f.blocks {
                for &v in &block.nodes { f.node(v).op.operands(&f.pool, |u| uses[u.0 as usize] += 1) }
                for_term(&block.term, |u| uses[u.0 as usize] += 1);
            }
        }
        for_term(&bl.term, |u| uses[u.0 as usize] -= 1);
        empty[b] = bl.params.iter().all(|p| uses[p.0 as usize] == 0);
        for_term(&bl.term, |u| uses[u.0 as usize] += 1);
    }
    let mut dead_code = false;
    let mut forwarded = false;
    for b in 0..n {
        if count[b] == 0 && b > 0 { continue }
        let mut term = std::mem::replace(&mut f.blocks[b].term, Term::Unreachable);
        for e in edges_mut(&mut term) {
            for _ in 0..8 {
                let t = e.to.0 as usize;
                if !empty[t] || t == b { break }
                let next = match &f.blocks[t].term {
                    Term::Jump(next) => next,
                    // A branch that this edge decides. Passing by a loop header
                    // would give the loop a second entry.
                    Term::Branch { cond, then, els } if !loops[t] => {
                        let c = match f.blocks[t].params.iter().position(|p| p == cond) { Some(i) => e.args[i], None => *cond };
                        match f.node(c).op { Op::Const(0) => els, Op::Const(_) => then, _ => break }
                    }
                    _ => break,
                };
                let params = &f.blocks[t].params;
                let args = next.args.iter().map(|a| params.iter().position(|p| p == a).map_or(*a, |i| e.args[i])).collect();
                let next = Edge { to: next.to, args };
                count[t] -= 1;
                count[next.to.0 as usize] += 1;
                if count[t] == 0 { for e in f.blocks[t].term.edges() { count[e.to.0 as usize] -= 1 } }
                *e = next;
                forwarded = true;
            }
        }
        if let Term::Branch { then, els, .. } = &term && then == els {
            count[then.to.0 as usize] -= 1;
            dead_code = true;
            forwarded = true;
            term = Term::Jump(then.clone());
        }
        f.blocks[b].term = term;
    }
    if forwarded || count[1..].contains(&0) {
        reorder(f);
        join(f);
    } else {
        join_counted(f, count);
    }
    CONTROL.set(Some(scratch));
    if dead_code { dead(f) }
}

/// Append blocks to their only predecessor when it goes nowhere else.
pub fn join(f: &mut Func) {
    let n = f.blocks.len();
    if n <= 1 { return }
    let mut count = vec![0u32; n];
    for bl in &f.blocks { for e in bl.term.edges() { count[e.to.0 as usize] += 1 } }
    join_counted(f, &mut count);
}

fn join_counted(f: &mut Func, count: &mut [u32]) {
    let n = f.blocks.len();
    let mut rep = vec![];
    // Not the same as `rep` being empty: a function may have no values at all.
    let mut joined = false;
    for b in 0..n {
        while let Term::Jump(e) = &f.blocks[b].term && count[e.to.0 as usize] == 1 && e.to.0 as usize != b {
            if !joined { rep = identity(f.nodes.len()); joined = true }
            let Term::Jump(e) = std::mem::replace(&mut f.blocks[b].term, Term::Unreachable) else { unreachable!() };
            let to = &mut f.blocks[e.to.0 as usize];
            let mut nodes = std::mem::take(&mut to.nodes);
            for (p, a) in std::mem::take(&mut to.params).into_iter().zip(e.args) { rep[p.0 as usize] = a }
            let term = std::mem::replace(&mut to.term, Term::Unreachable);
            let bl = &mut f.blocks[b];
            if bl.nodes.is_empty() { bl.nodes = nodes } else { bl.nodes.append(&mut nodes) }
            bl.term = term;
            count[e.to.0 as usize] = 2;
        }
    }
    if !joined { return }
    reorder(f);
    rewrite(f, &rep);
    recycle(rep);
}
