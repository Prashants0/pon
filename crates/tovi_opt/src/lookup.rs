//! `match` that only chooses between constants reads them from a table: `match x { 0 => 7, 1 => 3, 2 => 99, .. }`.
//!
//! What is one tree of comparisons of a number here has only constants at its ends, which all lead to the same place. The
//! number gets the last place of the table if it is outside of it, so nothing is left that a processor could guess wrong. If all other numbers lead elsewhere, those between
//! the cases have a value in the table that no case has: `match byte { 0 => Halt, 1 => Load, 16 => Add, .., _ => return None }`.
use crate::cfg::*;
use crate::hoist::limits;
use crate::walk::{Range, plain};
use tovi_ir::table::{Plan, Test, Tree, is_dense, is_sparse, plan};
use tovi_ir::{BinOp, CmpOp, Table, Ty};
use tovi_ssa::interp::mask;
use tovi_ssa::{Block, BlockId, Edge, Func, Node, Op, Term, Value};
use std::sync::Arc;

/// Fewer parts than this, the one of all others included, are chosen from as fast one after another. From 4 cases
/// on, a table took 25 to 45 % less time on a Neoverse N2 and an EPYC 7763, and much less where the numbers come in no order.
/// It takes a little more where the next number depends on what comes out and the processor always guesses right.
const FEW: usize = 5;
/// More different values than this take more loads than a jump is worth.
const MAX_COLUMNS: usize = 3;

/// The number that a condition compares, and how.
fn test(f: &Func, cond: Value) -> Option<(Value, Test)> {
    let Op::Cmp { op, a, b } = f.node(cond).op else { return None };
    let (ty, Op::Const(c)) = (f.ty(a), f.node(b).op) else { return None };
    if !ty.is_int() { return None }
    let mut t = Test { bits: ty.bits(), add: 0, op, signed: ty.is_signed(), c };
    // The same bits, whatever their sign means.
    let same = |mut v: Value| { while let Op::Cast(x) = f.node(v).op && f.ty(x).is_int() && f.ty(x).bits() == t.bits { v = x } v };
    let mut of = same(a);
    if let Op::Bin { op: op @ (BinOp::Add | BinOp::Sub), a: x, b: k, trap: false, .. } = f.node(of).op && let Op::Const(k) = f.node(k).op {
        t.add = if op == BinOp::Add { k } else { k.wrapping_neg() };
        of = same(x);
    }
    Some((of, t))
}

/// Where an edge leads to in the end, or NONE if to a return, and with what.
fn end<'f>(f: &'f Func, e: &'f Edge) -> (u32, &'f [Value]) {
    let bl = &f.blocks[e.to.0 as usize];
    if bl.params.is_empty() && bl.nodes.is_empty() {
        match &bl.term {
            Term::Jump(next) if next.to != e.to => return (next.to.0, &next.args),
            Term::Return(Some(v)) => return (NONE, std::slice::from_ref(v)),
            _ => {}
        }
    }
    (e.to.0, &e.args)
}

/// Returns whether anything changed.
pub fn lookup(f: &mut Func, range: &[Range]) -> bool {
    let is_test = |bl: &Block| matches!(bl.term, Term::Branch { cond, .. } if matches!(f.node(cond).op, Op::Cmp { b, .. } if matches!(f.node(b).op, Op::Const(_))));
    if f.blocks.iter().filter(|bl| is_test(bl)).count() + 1 < FEW { return false }
    let n = f.blocks.len();
    // Per block, and for returns: how many ways with constants lead there. A table is for one that has several.
    let mut ways = vec![0u32; n + 1];
    for e in f.blocks.iter().filter(|bl| is_test(bl)).flat_map(|bl| bl.term.edges()) {
        let (to, args) = end(f, e);
        ways[n.min(to as usize)] += args.iter().any(|v| matches!(f.node(*v).op, Op::Const(_))) as u32;
    }
    if ways.iter().all(|&w| (w as usize) < FEW - 1) { return false }
    let mut count = vec![0u32; n];
    for bl in &f.blocks { for e in bl.term.edges() { count[e.to.0 as usize] += 1 } }
    let mut place = vec![NONE; n];
    // Per block: a table that starts there was looked for with one before it.
    let mut as_bad = vec![false; n];
    let mut tree = Tree::default();
    let mut changed = false;
    for b in 0..n {
        if as_bad[b] { continue }
        let Term::Branch { cond, .. } = f.blocks[b].term else { continue };
        let Some((of, first)) = test(f, cond) else { continue };
        let mut tests = vec![(b, first)];
        tree.root();
        let mut i = 0;
        while i < tests.len() {
            if !tree.goes_on(i) { i += 1; continue }
            let Term::Branch { then, els, .. } = &f.blocks[tests[i].0].term else { unreachable!() };
            for s in [then.to.0 as usize, els.to.0 as usize] {
                let bl = &f.blocks[s];
                let Term::Branch { cond, .. } = bl.term else { continue };
                if count[s] != 1 || s == b || place[s] != NONE || !bl.params.is_empty() { continue }
                let Some((o, t)) = test(f, cond) else { continue };
                // What it computes is computed before all of them.
                let simple = |v: &Value| matches!(f.node(*v).op, Op::Const(_) | Op::Cmp { .. } | Op::Cast(_) | Op::Bin { op: BinOp::Add | BinOp::Sub, trap: false, .. });
                if (o, t.bits) != (of, first.bits) || !bl.nodes.iter().all(simple) { continue }
                place[s] = tests.len() as u32;
                tests.push((s, t));
                tree.add(i);
            }
            i += 1;
        }
        let mut borders = vec![];
        // Constants for fewer places than a table has are none for a part of the tree either.
        let gives = |e: &Edge| place[e.to.0 as usize] == NONE && end(f, e).1.iter().any(|v| matches!(f.node(*v).op, Op::Const(_)));
        let some = tests.iter().flat_map(|t| f.blocks[t.0].term.edges()).filter(|e| gives(e)).take(FEW - 1).count();
        let new = if some < FEW - 1 { None } else { choose(f, &place, &tests, &mut borders, of, range) };
        for t in &tests[1..] { place[t.0] = NONE }
        let Some(choice) = new else {
            for i in tree.as_bad(is_sparse(FEW, first.bits, &borders)) { as_bad[tests[i].0] = true }
            continue;
        };
        changed = true;
        for t in &tests[1..] {
            let mut nodes = std::mem::take(&mut f.blocks[t.0].nodes);
            f.blocks[b].nodes.append(&mut nodes);
        }
        build(f, b, of, first.bits, choice);
        for t in &tests[1..] { (f.blocks[t.0].term, count[t.0]) = (Term::Unreachable, 0) }
    }
    if changed {
        reorder(f);
        crate::clean::dead(f);
        crate::clean::control(f);
    }
    changed
}

/// What comes out for `from`, `from + 1` and so on.
struct Choice {
    from: u64,
    /// Per number, what the arguments that differ are.
    rows: Vec<Vec<u64>>,
    /// Can the number be another one? Then it gets the last row, or goes to `other`.
    check: bool,
    /// NONE: it returns.
    to: u32,
    /// The arguments. None for those from the table, in the order of `rows`.
    args: Vec<(Option<Value>, Ty)>,
    other: Option<Edge>,
    /// The argument from the table that has this value for a number that goes elsewhere, and where to.
    hole: Option<(usize, u64, Edge)>,
}

fn choose(f: &Func, place: &[u32], tests: &[(usize, Test)], borders: &mut Vec<u64>, of: Value, range: &[Range]) -> Option<Choice> {
    let bits = tests[0].1.bits;
    let edge = |(b, k): (usize, bool)| { let Term::Branch { then, els, .. } = &f.blocks[b].term else { unreachable!() }; if k { then } else { els } };
    let go = |n: u64| {
        let mut i = 0;
        loop {
            let (b, t) = tests[i];
            let k = t.holds(n);
            match place[edge((b, k)).to.0 as usize] { NONE => return (b, k), next => i = next as usize }
        }
    };
    let at = |e: (usize, bool)| end(f, edge(e));
    let bit = |v: Value| match f.node(v).op { Op::Const(c) => Some(c), _ => None };
    let same = |a: (usize, bool), b: (usize, bool)| { let (a, b) = (at(a), at(b)); a == b || a.0 == b.0 && a.1.iter().zip(b.1).all(|(a, b)| a == b || bit(*a).is_some() && bit(*a) == bit(*b)) };
    for (_, t) in tests { t.borders(borders) }
    let Plan { mut from, to: mut ends, other } = plan(FEW, bits, borders, go, same)?;
    // Where the number cannot be outside, or only a little, every number has a row.
    let mut check = true;
    if let Some((lo, hi)) = limits(range, of) && is_dense(hi.wrapping_sub(lo) as u64, tests.len()) {
        from = tests[0].1.cut(lo as u64);
        ends = (lo..=hi).map(|n| go(tests[0].1.cut(n as u64))).collect();
        check = false;
    }
    let (to, args) = at(*ends.iter().find(|e| !same(**e, other))?);
    if args.is_empty() { return None }
    let all = |e: (usize, bool)| { let e = at(e); e.0 == to && e.1.iter().zip(args).all(|(a, b)| a == b || bit(*a).is_some() && bit(*b).is_some()) };
    let last = !check || all(other);
    // All that are no constants have to go to the same place.
    let out = if last { ends.iter().copied().find(|e| !all(*e)) } else { Some(other) };
    let holes = ends.iter().any(|e| !all(*e));
    if holes && !ends.iter().all(|e| all(*e) || out.is_some_and(|o| same(*e, o))) { return None }
    if holes && (0..ends.len()).filter(|&i| all(ends[i]) && (i == 0 || !same(ends[i], ends[i - 1]))).count() + 1 < FEW { return None }
    if check && last { ends.push(other) }
    let differs: Vec<bool> = (0..args.len()).map(|i| ends.iter().filter(|e| all(**e)).any(|e| { let v = at(*e).1[i]; v != args[i] && bit(v) != bit(args[i]) })).collect();
    let columns = || differs.iter().zip(args).filter(|d| *d.0).map(|d| f.ty(*d.1));
    // `matches!` is done with fewer tests.
    if columns().all(|t| t == Ty::Bool) || columns().count() > MAX_COLUMNS { return None }
    let mut rows: Vec<Vec<u64>> = ends.iter().map(|e| if !all(*e) { vec![] } else { at(*e).1.iter().zip(&differs).filter(|d| *d.1).map(|d| bit(*d.0).unwrap_or(0)).collect() }).collect();
    let mut hole = None;
    if holes {
        // The smallest value that is free.
        let (i, k) = columns().enumerate().filter(|c| c.1.is_int()).find_map(|(i, ty)| {
            let mut used: Vec<u64> = rows.iter().filter(|r| !r.is_empty()).map(|r| mask(ty, r[i])).collect();
            used.sort_unstable();
            used.dedup();
            let k = used.iter().zip(0..).take_while(|(u, k)| *u == k).count() as u64;
            (k < 1 << (ty.bits() - 1)).then_some((i, k))
        })?;
        for r in &mut rows { if r.is_empty() { *r = vec![0; columns().count()]; r[i] = k } }
        hole = Some((i, k, edge(out?).clone()));
    }
    Some(Choice { from, rows, check, to, args: args.iter().zip(&differs).map(|(v, d)| ((!d).then_some(*v), f.ty(*v))).collect(), other: (!last).then(|| edge(other).clone()), hole })
}

/// The new end of block `b`.
fn build(f: &mut Func, b: usize, of: Value, bits: u32, c: Choice) {
    fn add(f: &mut Func, b: usize, op: Op, ty: Ty) -> Value {
        f.nodes.push(Node { op, ty });
        let v = Value(f.nodes.len() as u32 - 1);
        f.blocks[b].nodes.push(v);
        v
    }
    /// Constants are in the first block, once each.
    fn int(f: &mut Func, c: u64, ty: Ty) -> Value {
        if let Some(&v) = f.blocks[0].nodes.iter().find(|v| f.node(**v) == &Node { op: Op::Const(c), ty }) { return v }
        f.nodes.push(Node { op: Op::Const(c), ty });
        let v = Value(f.nodes.len() as u32 - 1);
        f.blocks[0].nodes.insert(0, v);
        v
    }
    let ty = match bits { 8 => Ty::U8, 16 => Ty::U16, 32 => Ty::U32, _ => Ty::U64 };
    let mut x = if f.ty(of) == ty { of } else { add(f, b, Op::Cast(of), ty) };
    if c.from != 0 { let k = int(f, mask(ty, c.from), ty); x = add(f, b, plain(BinOp::Sub, x, k), ty) }
    let mut here = b;
    if c.check {
        let last = c.rows.len() as u64 - c.other.is_none() as u64;
        let k = int(f, last, ty);
        let inside = add(f, b, Op::Cmp { op: CmpOp::Lt, a: x, b: k }, Ty::Bool);
        match c.other {
            None => x = add(f, b, Op::Select { cond: inside, a: x, b: k }, ty),
            Some(els) => {
                here = f.blocks.len();
                let loop_depth = f.blocks[b].loop_depth;
                f.blocks.push(Block { params: vec![], nodes: vec![], term: Term::Unreachable, loop_depth });
                f.blocks[b].term = Term::Branch { cond: inside, then: Edge { to: BlockId(here as u32), args: vec![] }, els };
            }
        }
    }
    let x = if ty == Ty::U64 { x } else { add(f, here, Op::Cast(x), Ty::U64) };
    // One column after another, the widest first.
    let mut columns: Vec<(usize, Ty)> = c.args.iter().filter(|a| a.0.is_none()).map(|a| a.1).enumerate().collect();
    columns.sort_by_key(|c| std::cmp::Reverse(c.1.size()));
    let mut bytes = vec![];
    let mut starts = vec![0; columns.len()];
    for &(i, ty) in &columns {
        starts[i] = bytes.len() as i32;
        for r in &c.rows { bytes.extend_from_slice(&r[i].to_le_bytes()[..ty.size() as usize]) }
    }
    f.tables.push(Arc::new(Table { bytes, ..Table::default() }));
    let table = add(f, here, Op::TableAddr(f.tables.len() as u32 - 1), Ty::Usize);
    let mut addrs: Vec<(u32, Value)> = vec![];
    let (mut i, mut mark) = (0, None);
    let args = c.args.into_iter().map(|(known, ty)| known.unwrap_or_else(|| {
        let size = ty.size();
        let addr = addrs.iter().find(|a| a.0 == size).map(|a| a.1).unwrap_or_else(|| {
            let far = if size == 1 { x } else { let k = int(f, size.trailing_zeros() as u64, Ty::U64); add(f, here, plain(BinOp::Shl, x, k), Ty::U64) };
            let far = add(f, here, Op::Cast(far), Ty::Usize);
            let v = add(f, here, plain(BinOp::Add, table, far), Ty::Usize);
            addrs.push((size, v));
            v
        });
        i += 1;
        let v = add(f, here, Op::Load { addr, off: starts[i - 1] }, ty);
        if c.hole.as_ref().is_some_and(|h| h.0 == i - 1) { mark = Some(v) }
        v
    })).collect::<Vec<_>>();
    if let (Some((_, k, then)), Some(v)) = (c.hole, mark) {
        let k = int(f, k, f.ty(v));
        let cond = add(f, here, Op::Cmp { op: CmpOp::Eq, a: v, b: k }, Ty::Bool);
        let (next, loop_depth) = (f.blocks.len(), f.blocks[here].loop_depth);
        f.blocks.push(Block { params: vec![], nodes: vec![], term: Term::Unreachable, loop_depth });
        f.blocks[here].term = Term::Branch { cond, then, els: Edge { to: BlockId(next as u32), args: vec![] } };
        here = next;
    }
    f.blocks[here].term = if c.to == NONE { Term::Return(args.first().copied()) } else { Term::Jump(Edge { to: BlockId(c.to), args }) };
}
