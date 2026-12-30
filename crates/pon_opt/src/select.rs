//! Small branches without side effects become selects.
//!
//! Which branches the processor would predict is unknown, so the amount of
//! work done for nothing has to be small. A wrong guess costs as much as some
//! forty simple instructions, which run up to eight at a time, so this is more
//! for them than for decimals and multiplications, whose results take longer.
use crate::cfg::*;
use crate::clean;
use crate::mem::{self, Lent, Slots};
use crate::hoist::limits;
use crate::walk::{Range, invert, plain};
use pon_ir::{BinOp, CmpOp, FloatOp, Ty};
use pon_ssa::{Edge, Func, Node, Op, Term, Value};

/// Work that may be done in vain, in simple instructions, and selects made.
const MAX_WORK: u32 = 8;
const MAX_SELECTS: usize = 2;
/// The same for the second half of `a && b`, where a branch goes away but the
/// halves still have to be worked out.
const MAX_SECOND: u32 = 2;

/// Cost of computing a node without need, or None if that is not allowed.
fn cost(f: &Func, v: Value) -> Option<u32> {
    let n = f.node(v);
    if n.op.has_effect(n.ty) { return None }
    let power = |v: Value| matches!(f.node(v).op, Op::Const(c) if (c.wrapping_sub(1)).is_power_of_two() || c.wrapping_add(1).is_power_of_two());
    Some(match n.op {
        Op::Const(_) => 0,
        // These may take longer than a branch that is predicted wrong.
        Op::CallC { .. } | Op::Float { op: FloatOp::Sqrt, .. } => return None,
        Op::Bin { op, .. } if n.ty.is_float() => if matches!(op, BinOp::Div | BinOp::Rem) { return None } else { 4 },
        Op::Float { .. } | Op::Fma { .. } | Op::Neg { .. } if n.ty.is_float() => 4,
        // From one kind of register to the other.
        Op::Bits(_) => 3,
        // Valid only where it is.
        Op::Load { .. } => return None,
        Op::Bin { op: BinOp::Mul, b, .. } => if power(b) { 3 } else { 6 },
        // Proved safe only where they are.
        Op::MulHi { .. } | Op::DivUnchecked { .. } | Op::RemUnchecked { .. } => return None,
        _ => 1,
    })
}

/// `if c { x } else { y }` where both sides return at once.
fn returns(f: &mut Func, b: usize, count: &mut [u32]) -> bool {
    let Term::Branch { cond, then, els } = &f.blocks[b].term else { return false };
    let (t, e, cond) = (then.to.0 as usize, els.to.0 as usize, *cond);
    if t == e { return false }
    let mut work = 0;
    for s in [t, e] {
        let bl = &f.blocks[s];
        if count[s] != 1 || !bl.params.is_empty() || !matches!(bl.term, Term::Return(Some(_))) { return false }
        for &v in &bl.nodes { let Some(c) = cost(f, v) else { return false }; work += c }
    }
    if work > MAX_WORK { return false }
    let mut out = [Value(0); 2];
    for (s, out) in [t, e].into_iter().zip(&mut out) {
        let mut nodes = std::mem::take(&mut f.blocks[s].nodes);
        f.blocks[b].nodes.append(&mut nodes);
        if let Term::Return(Some(v)) = std::mem::replace(&mut f.blocks[s].term, Term::Unreachable) { *out = v }
        count[s] = 0;
    }
    let [x, y] = out;
    let v = if x == y { x } else {
        let ty = f.ty(x);
        choose(f, b, cond, x, y, ty)
    };
    f.blocks[b].term = Term::Return(Some(v));
    true
}

/// `if a && b { x } else { y }` and the like as one branch: block `b` ends in a
/// branch to a block that does little but branch again, and both can go to the
/// same place with the same arguments.
fn both(f: &mut Func, b: usize, count: &mut [u32], rep: &[Value]) -> bool {
    let same = |x: &Edge, y: &Edge| x.to == y.to && x.args.iter().zip(&y.args).all(|(&x, &y)| resolve(rep, x) == resolve(rep, y));
    for first in [true, false] {
        let Term::Branch { cond, then, els } = &f.blocks[b].term else { return false };
        let (near, far) = if first { (then, els) } else { (els, then) };
        let s = near.to.0 as usize;
        let bl = &f.blocks[s];
        let Term::Branch { cond: second, then: t, els: e } = &bl.term else { continue };
        if count[s] != 1 || !bl.params.is_empty() || s == b { continue }
        let mut work = 0;
        if !bl.nodes.iter().all(|&v| cost(f, v).is_some_and(|c| { work += c; work <= MAX_SECOND })) { continue }
        // The branch goes to `far` unless both hold, or if one does.
        let (turn, rest) = if same(if first { e } else { t }, far) { (false, if first { t } else { e }) }
            else if same(if first { t } else { e }, far) { (true, if first { e } else { t }) } else { continue };
        let (cond, second, far, rest) = (*cond, *second, far.clone(), rest.clone());
        let mut nodes = std::mem::take(&mut f.blocks[s].nodes);
        f.blocks[b].nodes.append(&mut nodes);
        f.blocks[s].term = Term::Unreachable;
        count[s] = 0;
        count[far.to.0 as usize] -= 1;
        let second = if turn { not(f, b, second) } else { second };
        let cond = add(f, b, plain(if first { BinOp::And } else { BinOp::Or }, cond, second), Ty::Bool);
        f.blocks[b].term = if first { Term::Branch { cond, then: rest, els: far } } else { Term::Branch { cond, then: far, els: rest } };
        return true;
    }
    false
}

/// `if c { p = x }`, where `p` was just read, as `p = if c { x } else { p }`.
/// Only where memory can certainly be written: text in the program cannot.
fn store(f: &mut Func, b: usize, count: &mut [u32], rep: &[Value], slots: &mut Option<Slots>, lent: &[Lent], range: &[Range]) -> bool {
    for first in [true, false] {
        let Term::Branch { cond, then, els } = &f.blocks[b].term else { return false };
        let (cond, side, other) = if first { (*cond, then, els) } else { (*cond, els, then) };
        let s = side.to.0 as usize;
        let bl = &f.blocks[s];
        let Term::Jump(next) = &bl.term else { continue };
        if count[s] != 1 || !bl.params.is_empty() || s == b || next.to != other.to { continue }
        let Some((&last, before)) = bl.nodes.split_last() else { continue };
        let Op::Store { addr, off, a } = f.node(last).op else { continue };
        let mut work = 0;
        if !before.iter().all(|&v| cost(f, v).is_some_and(|c| { work += c; work <= MAX_WORK })) { continue }
        let ty = f.ty(a);
        let old = f.blocks[b].nodes.iter().rev().take_while(|&&v| !f.node(v).op.writes()).find(|&&v| {
            let n = f.node(v);
            n.ty == ty && matches!(n.op, Op::Load { addr: x, off: y } if y == off && resolve(rep, x) == resolve(rep, addr))
        });
        let Some(&old) = old else { continue };
        let slots = slots.get_or_insert_with(|| Slots::all(f, lent));
        let place = mem::place(f, slots, addr, off as i64, ty.size() as u64, |v| limits(range, v));
        if !slots.writable(&place) { continue }
        let mut nodes = std::mem::take(&mut f.blocks[s].nodes);
        nodes.pop();
        f.blocks[b].nodes.append(&mut nodes);
        let new = if first { choose(f, b, cond, a, old, ty) } else { choose(f, b, cond, old, a, ty) };
        f.nodes[last.0 as usize].op = Op::Store { addr, off, a: new };
        f.blocks[b].nodes.push(last);
        // What the sides pass on may still differ, so the branch stays for now.
        return true;
    }
    false
}

/// Returns whether anything changed.
pub fn select(f: &mut Func, lent: &[Lent], range: &[Range]) -> bool {
    if !f.blocks.iter().any(|b| matches!(b.term, Term::Branch { .. })) { return false }
    let n = f.blocks.len();
    thread_local! { static COUNT: std::cell::Cell<Vec<u32>> = const { std::cell::Cell::new(Vec::new()) }; }
    let mut count = COUNT.take();
    count.clear();
    count.resize(n, 0);
    for bl in &f.blocks { for e in bl.term.edges() { count[e.to.0 as usize] += 1 } }
    let mut rep = identity(f.nodes.len());
    let mut changed = false;
    let mut slots: Option<Slots> = None;
    // Inner branches first.
    for b in (0..n).rev() {
        // Whether there was a panic is no value.
        if matches!(f.blocks[b].term, Term::Branch { cond, .. } if clean::landing(f, cond)) { continue }
        if returns(f, b, &mut count) {
            while rep.len() < f.nodes.len() { rep.push(Value(rep.len() as u32)) }
            changed = true;
            continue;
        }
        while let Term::Branch { cond, then, els } = &f.blocks[b].term {
            let cond = *cond;
            // Where a side ends up, with what, after doing how much.
            let side = |e: &Edge, other: &Edge| -> Option<(&Edge, u32, bool)> {
                let t = e.to.0 as usize;
                let bl = &f.blocks[t];
                if count[t] != 1 || !bl.params.is_empty() || t == b || e.to == other.to { return None }
                let Term::Jump(next) = &bl.term else { return None };
                if next.to == e.to { return None }
                let mut work = 0;
                for &v in &bl.nodes {
                    work += cost(f, v)?;
                    if work > MAX_WORK { return None }
                }
                Some((next, work, true))
            };
            let (t, e) = (side(then, els), side(els, then));
            let (t, e) = match (t, e) {
                (Some(t), Some(e)) if t.0.to == e.0.to => (t, e),
                (Some(t), _) if t.0.to == els.to => (t, (els, 0, false)),
                (_, Some(e)) if e.0.to == then.to => ((then, 0, false), e),
                _ if then.to == els.to => ((then, 0, false), (els, 0, false)),
                _ => {
                    if !both(f, b, &mut count, &rep) && !store(f, b, &mut count, &rep, &mut slots, lent, range) { break }
                    while rep.len() < f.nodes.len() { rep.push(Value(rep.len() as u32)) }
                    changed = true;
                    continue;
                }
            };
            let pairs = |t: &Edge, e: &Edge| t.args.iter().zip(&e.args).filter(|(a, b)| resolve(&rep, **a) != resolve(&rep, **b)).count();
            if t.1 + e.1 > MAX_WORK || pairs(t.0, e.0) > MAX_SELECTS { break }
            changed = true;
            let (tb, eb) = (then.to.0 as usize, els.to.0 as usize);
            let to = t.0.to.0 as usize;
            let taken = [(t.2, tb), (e.2, eb)];
            let Term::Branch { then, els, .. } = std::mem::replace(&mut f.blocks[b].term, Term::Unreachable) else { unreachable!() };
            let mut ends = [then, els];
            for ((taken, from), end) in taken.into_iter().zip(&mut ends) {
                if !taken { continue }
                let mut nodes = std::mem::take(&mut f.blocks[from].nodes);
                f.blocks[b].nodes.append(&mut nodes);
                let Term::Jump(next) = std::mem::replace(&mut f.blocks[from].term, Term::Unreachable) else { unreachable!() };
                *end = next;
                count[from] = 0;
            }
            count[to] -= 1;
            let [mut left, right] = ends;
            for (x, y) in left.args.iter_mut().zip(right.args) {
                let (a, b2) = (resolve(&rep, *x), resolve(&rep, y));
                *x = if a == b2 { a } else { choose(f, b, cond, a, b2, f.ty(a)) };
            }
            while rep.len() < f.nodes.len() { rep.push(Value(rep.len() as u32)) }
            if count[to] > 1 || to == b || clean::apart(f, b, to) { f.blocks[b].term = Term::Jump(left); break }
            // The place where the sides met follows directly.
            let at = &mut f.blocks[to];
            for (p, a) in std::mem::take(&mut at.params).into_iter().zip(left.args) { rep[p.0 as usize] = a }
            let mut nodes = std::mem::take(&mut at.nodes);
            let term = std::mem::replace(&mut at.term, Term::Unreachable);
            count[to] = 0;
            f.blocks[b].nodes.append(&mut nodes);
            f.blocks[b].term = term;
        }
    }
    if changed {
        reorder(f);
        rewrite(f, &rep);
        // Selects that went into others.
        crate::clean::dead(f);
    }
    if count.capacity() <= 65536 { COUNT.set(count); }
    recycle(rep);
    changed
}

fn add(f: &mut Func, b: usize, op: Op, ty: Ty) -> Value {
    f.nodes.push(Node { op, ty });
    let v = Value(f.nodes.len() as u32 - 1);
    f.blocks[b].nodes.push(v);
    v
}

fn not(f: &mut Func, b: usize, v: Value) -> Value {
    let op = match f.node(v).op {
        Op::Cmp { op, a, b } if !f.ty(a).is_float() || matches!(op, CmpOp::Eq | CmpOp::Ne) => Op::Cmp { op: invert(op), a, b },
        _ => Op::Not(v),
    };
    add(f, b, op, Ty::Bool)
}

/// `if cond { x } else { y }` at the end of block `b`.
fn choose(f: &mut Func, b: usize, cond: Value, x: Value, y: Value, ty: Ty) -> Value {
    // A filtered sum only waits on the add if we select the term first.
    if ty.is_int() {
        for (sum, old, yes) in [(x, y, true), (y, x, false)] {
            if let Op::Bin { op: BinOp::Add, a, b: rhs, trap: false, .. } = f.node(sum).op
                && (a == old || rhs == old) && f.node(old).op == Op::Param {
                let term = if a == old { rhs } else { a };
                if matches!(f.node(term).op, Op::Const(_)) { break }
                let zero = add(f, b, Op::Const(0), ty);
                let (a, other) = if yes { (term, zero) } else { (zero, term) };
                let part = add(f, b, Op::Select { cond, a, b: other }, ty);
                return add(f, b, plain(BinOp::Add, old, part), ty)
            }
        }
    }
    let op = match (f.node(x).op, f.node(y).op) {
        (Op::Const(1), Op::Const(0)) if ty == Ty::Bool => return cond,
        (Op::Const(1), Op::Const(0)) if ty.is_int() => Op::Cast(cond),
        (Op::Const(1), _) if ty == Ty::Bool => plain(BinOp::Or, cond, y),
        (_, Op::Const(0)) if ty == Ty::Bool => plain(BinOp::And, cond, x),
        // `if cond && inner { n + 1 } else { n }`: `n` goes through one select, not two.
        (Op::Select { cond: inner, a, b: other }, _) if other == y => Op::Select { cond: add(f, b, plain(BinOp::And, cond, inner), Ty::Bool), a, b: y },
        (Op::Select { cond: inner, a, b: other }, _) if a == y => {
            let inner = not(f, b, inner);
            Op::Select { cond: add(f, b, plain(BinOp::And, cond, inner), Ty::Bool), a: other, b: y }
        }
        (_, Op::Select { cond: inner, a, b: other }) if a == x => Op::Select { cond: add(f, b, plain(BinOp::Or, cond, inner), Ty::Bool), a: x, b: other },
        (_, Op::Select { cond: inner, a, b: other }) if other == x => {
            let inner = not(f, b, inner);
            Op::Select { cond: add(f, b, plain(BinOp::Or, cond, inner), Ty::Bool), a: x, b: a }
        }
        _ => Op::Select { cond, a: x, b: y },
    };
    add(f, b, op, ty)
}
