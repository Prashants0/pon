//! Arguments that nothing reads.
//!
//! `enum V { I(i64), F(f64), .. }` has one place for both numbers, and in registers that is two values: the bits as a whole number
//! and as a decimal. Whoever makes `V::F(x)` passes both on, so a sum of decimals in a loop would also go to a register for
//! whole numbers in each turn. The number of the variant goes along the same way. With it known, all ways from there
//! are followed: if none of them reads the value, 0 is passed instead, and what made the value is dead.
//!
//! Only functions with `Op::Bits` are looked at, and only values that such a node has a part in.
use crate::cfg::*;
use pon_ir::{BinOp, CmpOp, Ty};
use pon_ssa::{Edge, Func, Node, Op, Term, Value, interp};

/// Blocks with what is known there, and nodes, that are looked at for one argument, and nodes for all of them.
const MAX_STATES: usize = 64;
const MAX_WORK: usize = 2000;
const MAX_ALL: usize = 12_000;
/// Rounds in which values are found that have a part of `Op::Bits`. Later ones are left as they are.
const MAX_ROUNDS: usize = 8;

/// At the start of `block`: numbers that are known, in order of the values, and the values that come from the argument.
struct State { block: u32, known: Vec<(Value, u64)>, from: Vec<Value>, open: bool }

struct Ways<'f> { f: &'f Func, dom: Dom, home: Vec<u32>, left: usize }
impl Ways<'_> {
    fn number(&self, known: &[(Value, u64)], v: Value) -> Option<u64> {
        if let Op::Const(c) = self.f.node(v).op { return Some(c) }
        known.iter().find(|k| k.0 == v).map(|k| k.1)
    }
    /// Does a way that begins with edge `e`, on which `known` holds, read what is passed as argument `i`?
    fn reads(&mut self, e: u32, i: usize) -> bool {
        let first = edge(self.f, e);
        let mut known = vec![];
        if let Term::Branch { cond, .. } = self.f.blocks[e as usize / 2].term { self.assume(&mut known, cond, e % 2 == 0) }
        let mut all: Vec<State> = vec![];
        self.go(&mut all, first, &known, &[], Some(i));
        let mut work = MAX_WORK.min(self.left);
        while let Some(s) = all.iter_mut().find(|s| s.open) {
            s.open = false;
            let (b, mut known, mut from) = (s.block as usize, s.known.clone(), s.from.clone());
            let bl = &self.f.blocks[b];
            if all.len() > MAX_STATES || work < bl.nodes.len() { self.left -= self.left.min(MAX_WORK); return true }
            work -= bl.nodes.len();
            self.left -= bl.nodes.len().min(self.left);
            for &v in &bl.nodes {
                let Node { op, ty } = *self.f.node(v);
                if matches!(op, Op::Const(_)) { continue }
                let mut ours = false;
                op.operands(&self.f.pool, |u| ours |= from.contains(&u));
                match op {
                    // What is not chosen is not read.
                    Op::Select { cond, a, b } if !from.contains(&cond) && let Some(c) = self.number(&known, cond) => {
                        let x = if c != 0 { a } else { b };
                        if from.contains(&x) { from.push(v) } else if let Some(c) = self.number(&known, x) { known.push((v, c)) }
                    }
                    Op::Bin { op: BinOp::And, a, b, .. } if [a, b].iter().any(|u| !from.contains(u) && self.number(&known, *u) == Some(0)) => known.push((v, 0)),
                    // Nothing happens but that a value is made of it.
                    Op::Cast(_) | Op::Bits(_) | Op::Not(_) | Op::Cmp { .. } | Op::Select { .. } | Op::Neg { trap: false, .. }
                        | Op::Bin { op: BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::And | BinOp::Or | BinOp::Xor | BinOp::Shl | BinOp::Shr, trap: false, .. } if ours => from.push(v),
                    _ if ours => return true,
                    _ => if let Some(c) = self.made(&known, op, ty) { known.push((v, c)) }
                }
            }
            match &bl.term {
                Term::Jump(e) => self.go(&mut all, e, &known, &from, None),
                Term::Branch { cond, then, els } => {
                    if from.contains(cond) { return true }
                    let c = self.number(&known, *cond);
                    for (e, truth) in [(then, true), (els, false)] {
                        if c.is_some_and(|c| (c != 0) != truth) { continue }
                        let mut known = known.clone();
                        if c.is_none() { self.assume(&mut known, *cond, truth) }
                        self.go(&mut all, e, &known, &from, None);
                    }
                }
                Term::Return(Some(v)) => if from.contains(v) { return true },
                Term::Return(None) | Term::Panic { .. } | Term::Unreachable => {}
            }
        }
        false
    }
    fn made(&self, known: &[(Value, u64)], op: Op, ty: Ty) -> Option<u64> {
        if ty.is_float() { return None }
        let of = |v: Value| self.number(known, v);
        Some(match op {
            Op::Cmp { op, a, b } => interp::cmp(op, self.f.ty(a), of(a)?, of(b)?) as u64,
            Op::Not(a) => interp::mask(ty, !of(a)?),
            Op::Cast(a) if self.f.ty(a).is_int() || self.f.ty(a) == Ty::Bool => interp::cast(self.f.ty(a), ty, of(a)?),
            Op::Bin { op: op @ (BinOp::Add | BinOp::Sub | BinOp::And | BinOp::Or | BinOp::Xor), a, b, trap: false, .. } => interp::bin(op, ty, of(a)?, of(b)?, false).ok()?,
            _ => return None,
        })
    }
    fn assume(&self, known: &mut Vec<(Value, u64)>, cond: Value, truth: bool) {
        let mut add = |v: Value, c: u64| if self.number(known, v).is_none() { known.push((v, c)) };
        add(cond, truth as u64);
        match self.f.node(cond).op {
            Op::Cmp { op, a, b } if op == (if truth { CmpOp::Eq } else { CmpOp::Ne }) && !self.f.ty(a).is_float() && let Op::Const(c) = self.f.node(b).op => add(a, c),
            _ => {}
        }
    }
    /// Go on along `e`. What was made in the block that it leads to, or where that does not have to pass, is no longer of interest.
    fn go(&self, all: &mut Vec<State>, e: &Edge, known: &[(Value, u64)], from: &[Value], first: Option<usize>) {
        let to = e.to.0 as usize;
        let stays = |v: Value| { let h = self.home[v.0 as usize]; h != to as u32 && self.dom.dominates(h as usize, to) };
        let mut now: Vec<(Value, u64)> = known.iter().copied().filter(|k| stays(k.0)).collect();
        let mut ours: Vec<Value> = from.iter().copied().filter(|&v| stays(v)).collect();
        for (i, (&p, &a)) in self.f.blocks[to].params.iter().zip(&e.args).enumerate() {
            if from.contains(&a) || first == Some(i) { ours.push(p) } else if !self.f.ty(p).is_float() && let Some(c) = self.number(known, a) { now.push((p, c)) }
        }
        if ours.is_empty() { return }
        now.sort_unstable_by_key(|k| k.0.0);
        match all.iter_mut().find(|s| s.block == to as u32 && s.known == now) {
            Some(s) => for v in ours { if !s.from.contains(&v) { s.from.push(v); s.open = true } },
            None => all.push(State { block: to as u32, known: now, from: ours, open: true }),
        }
    }
}

/// Returns whether anything changed.
pub fn views(f: &mut Func) -> bool {
    let bits = |n: &Node| matches!(n.op, Op::Bits(_));
    if !f.blocks.iter().any(|b| b.nodes.iter().any(|&v| bits(f.node(v)))) { return false }
    // Values that have a part of the bits of something.
    let mut part = vec![false; f.nodes.len()];
    for _ in 0..MAX_ROUNDS {
        let mut more = false;
        for bl in &f.blocks {
            for &v in &bl.nodes {
                if part[v.0 as usize] { continue }
                let yes = match f.node(v).op { Op::Bits(_) => true, Op::Cast(a) => part[a.0 as usize], Op::Select { a, b, .. } => part[a.0 as usize] || part[b.0 as usize], _ => false };
                part[v.0 as usize] = yes;
                more |= yes;
            }
            for e in bl.term.edges() {
                for (&p, a) in f.blocks[e.to.0 as usize].params.iter().zip(&e.args) { if part[a.0 as usize] && !part[p.0 as usize] { part[p.0 as usize] = true; more = true } }
            }
        }
        if !more { break }
    }
    let preds = Preds::new(f);
    let mut home = vec![NONE; f.nodes.len()];
    for (b, bl) in f.blocks.iter().enumerate() { for v in bl.params.iter().chain(&bl.nodes) { home[v.0 as usize] = b as u32 } }
    let mut ways = Ways { f, dom: Dom::new(f.blocks.len(), &preds), home, left: MAX_ALL };
    let mut unread: Vec<(u32, usize)> = vec![];
    for (b, bl) in f.blocks.iter().enumerate() {
        for (i, &p) in bl.params.iter().enumerate() {
            if !part[p.0 as usize] { continue }
            let first = unread.len();
            let (mut made, mut rest) = (false, 0);
            for &e in preds.of(b) {
                let a = edge(f, e).args[i];
                if matches!(f.node(a).op, Op::Const(_)) { continue }
                if ways.reads(e, i) { rest += 1; continue }
                made |= !matches!(f.node(a).op, Op::Param | Op::Load { .. });
                unread.push((e, i));
            }
            // What is only passed on is in a register anyway, so it is as good as a 0.
            if !made && rest > 0 { unread.truncate(first) }
        }
    }
    if unread.is_empty() { return false }
    let mut zeros: Vec<Value> = vec![];
    for (e, i) in unread {
        let ty = f.ty(edge(f, e).args[i]);
        let zero = zeros.iter().copied().find(|&z| f.ty(z) == ty).unwrap_or_else(|| {
            f.nodes.push(Node { op: Op::Const(0), ty });
            zeros.push(Value(f.nodes.len() as u32 - 1));
            zeros[zeros.len() - 1]
        });
        if let Some(e) = edges_mut(&mut f.blocks[e as usize / 2].term).nth(e as usize % 2) { e.args[i] = zero }
    }
    f.blocks[0].nodes.splice(0..0, zeros);
    true
}
