//! Is a number one of several? `c == 'a' || c == 'A'` and `matches!(c, 'a'..='z' | 'A'..='Z' | '_')` are chains of tests of
//! the same number, once `select` has made one condition of them. Here they become fewer tests:
//! neighbours go into one range, two sets that differ in one bit of the number lose that bit first, and many that are
//! close together become a look into a word of 64 bits. Numbers that all have to be 0, or all below 8, are tested as one.
use crate::cfg::*;
use crate::walk::plain;
use tovi_ir::{BinOp, CmpOp, Ty};
use tovi_ssa::interp::mask;
use tovi_ssa::{Func, Node, Op, Value};

/// More tests than this in one condition are left as they are.
const MOST: usize = 64;

/// The number, seen as bits without a sign, is from `lo` to `hi` after the bits `without` are gone from it.
#[derive(Clone, Copy)]
struct Test { lo: u64, hi: u64, without: u64 }
impl Test {
    /// In simple operations, without those that make a value of the flags and join it with the others.
    /// `less`: what the difference of two numbers costs. `signed`: whether it may be compared as a number with a sign.
    fn cost(&self, most: u64, less: usize, signed: bool) -> usize {
        1 + (if self.lo == self.hi || self.lo == 0 || self.hi == most || signed && self.end(most).is_some() { 0 } else { less }) + (self.without != 0) as usize
    }
    /// If it goes to the largest number with a sign or begins with the smallest one: one comparison with a sign that says the same.
    fn end(&self, most: u64) -> Option<(CmpOp, u64)> {
        let half = most / 2 + 1;
        if self.without != 0 { None }
        else if self.hi == half - 1 { Some((CmpOp::Ge, self.lo)) }
        else if self.lo == half { Some((CmpOp::Lt, if self.hi == most { 0 } else { self.hi + 1 })) }
        else { None }
    }
}
/// `of` is the number, `by` the widest form of it that a test uses.
struct Group { of: Value, by: Value, sets: Vec<(u64, u64)>, from: Vec<Value>, /** What `from` costs. */ before: usize }

fn unsigned(ty: Ty) -> Ty { match ty { Ty::I8 => Ty::U8, Ty::I16 => Ty::U16, Ty::I32 => Ty::U32, Ty::I64 => Ty::U64, _ => ty } }

/// What a condition says of a number: it is in one of `sets`. The number comes as it is and as it is used, last the simple operations.
struct Says { of: Value, by: Value, sets: Vec<(u64, u64)>, cost: usize }

/// The condition `v`, or that it is false if `not`.
fn says(f: &Func, v: Value, not: bool, x64: bool) -> Option<Says> {
    let Op::Cmp { op, a, b } = f.node(v).op else { return None };
    let (ty, Op::Const(c)) = (f.ty(a), f.node(b).op) else { return None };
    if !ty.is_int() { return None }
    let most = mask(ty, u64::MAX);
    let less = match (op, not) {
        (CmpOp::Eq, false) | (CmpOp::Ne, true) => None,
        (CmpOp::Lt, _) => Some(!not),
        (CmpOp::Ge, _) => Some(not),
        _ => return None,
    };
    let (mut by, mut cost) = (a, 1);
    let mut sets = match less {
        None => vec![(c, c)],
        // Numbers below 0 are the upper half without a sign.
        Some(less) if ty.is_signed() => {
            let half = most / 2 + 1;
            match (less, c < half) {
                (true, true) if c > 0 => vec![(0, c - 1), (half, most)],
                (true, true) => vec![(half, most)],
                (true, false) if c > half => vec![(half, c - 1)],
                (false, true) => vec![(c, half - 1)],
                (false, false) => vec![(0, half - 1), (c, most)],
                _ => return None,
            }
        }
        Some(true) if c > 0 => match f.node(a).op {
            Op::Bin { op: BinOp::Sub, a: x, b: k, trap: false, .. } if let Op::Const(k) = f.node(k).op => {
                (by, cost) = (x, 1 + difference(most, x64));
                vec![(k, k.checked_add(c - 1).filter(|&hi| hi <= most)?)]
            }
            _ => vec![(0, c - 1)],
        },
        Some(false) => vec![(c, most)],
        _ => return None,
    };
    // Bits that a conversion adds are 0, so they say nothing.
    let mut of = by;
    while let Op::Cast(x) = f.node(of).op {
        let (from, to) = (f.ty(x), f.ty(of));
        if !from.is_int() || from.bits() > to.bits() || from.bits() < to.bits() && from.is_signed() { break }
        of = x;
    }
    let top = mask(f.ty(of), u64::MAX);
    sets.retain(|s| s.0 <= top);
    for s in &mut sets { s.1 = s.1.min(top) }
    (!sets.is_empty()).then_some(Says { of, by, sets, cost })
}

/// The same as `sets` with fewer tests.
fn fewer(sets: &mut Vec<(u64, u64)>) -> Vec<Test> {
    sets.sort_unstable();
    let mut whole: Vec<(u64, u64)> = vec![];
    for &(lo, hi) in &*sets {
        match whole.last_mut() {
            Some(l) if lo <= l.1.saturating_add(1) => l.1 = l.1.max(hi),
            _ => whole.push((lo, hi)),
        }
    }
    let mut out: Vec<Test> = vec![];
    for (lo, hi) in whole {
        let pair = out.iter_mut().find(|t| {
            let bit = lo - t.lo;
            t.without == 0 && bit.is_power_of_two() && hi - lo == t.hi - t.lo && (t.lo | t.hi) & bit == 0 && t.hi - t.lo < bit
        });
        match pair { Some(t) => t.without = lo - t.lo, None => out.push(Test { lo, hi, without: 0 }) }
    }
    out
}

/// The numbers up to `top` that are not in `sets`, which are in order, if they are one range.
fn others(sets: &[(u64, u64)], top: u64) -> Option<(u64, u64)> {
    // The first number after all sets so far
    let (mut next, mut found) = (Some(0), None);
    for &(lo, hi) in sets {
        let Some(from) = next else { break };
        if lo > from && found.replace((from, lo - 1)).is_some() { return None }
        if hi >= from { next = (hi < top).then(|| hi + 1) }
    }
    match next { Some(from) if found.is_some() || from == 0 => None, Some(from) => Some((from, top)), None => found }
}

/// What the difference of two numbers up to `most` costs. ARM64 compares 32 bits or more, so what is above a small one has to go.
fn difference(most: u64, x64: bool) -> usize { 1 + (!x64 && most < u32::MAX as u64) as usize }

struct New<'f> { f: &'f mut Func, /** To stand before the condition. */ nodes: Vec<Value>, consts: Vec<Value> }
impl New<'_> {
    fn add(&mut self, op: Op, ty: Ty) -> Value {
        self.f.nodes.push(Node { op, ty });
        let v = Value(self.f.nodes.len() as u32 - 1);
        self.nodes.push(v);
        v
    }
    fn int(&mut self, ty: Ty, c: u64) -> Value {
        let is = |f: &Func, v: Value| f.node(v).op == Op::Const(c) && f.ty(v) == ty;
        let f = &*self.f;
        let first = f.blocks[0].nodes.iter().take_while(|v| matches!(f.node(**v).op, Op::Const(_)));
        if let Some(&v) = first.chain(&self.consts).find(|&&v| is(f, v)) { return v }
        self.f.nodes.push(Node { op: Op::Const(c), ty });
        let v = Value(self.f.nodes.len() as u32 - 1);
        self.consts.push(v);
        v
    }
    fn cmp(&mut self, op: CmpOp, a: Value, c: u64) -> Value {
        let b = self.int(self.f.ty(a), c);
        self.add(Op::Cmp { op, a, b }, Ty::Bool)
    }
    fn less(&mut self, a: Value, c: u64) -> Value { if c == 0 { a } else { let k = self.int(self.f.ty(a), c); self.add(plain(BinOp::Sub, a, k), self.f.ty(a)) } }
    /// `signed` is the same number with a sign, if there is one.
    fn test(&mut self, by: Value, signed: Option<Value>, t: Test, not: bool) -> Value {
        let ty = self.f.ty(by);
        let most = mask(ty, u64::MAX);
        if t.lo != t.hi && let (Some(x), Some((op, c))) = (signed, t.end(most)) {
            return self.cmp(match (op, not) { (CmpOp::Ge, true) => CmpOp::Lt, (CmpOp::Lt, true) => CmpOp::Ge, _ => op }, x, c);
        }
        let by = if t.without == 0 { by } else { let k = self.int(ty, most & !t.without); self.add(plain(BinOp::And, by, k), ty) };
        if t.lo == t.hi { return self.cmp(if not { CmpOp::Ne } else { CmpOp::Eq }, by, t.lo) }
        if t.hi == most { return self.cmp(if not { CmpOp::Lt } else { CmpOp::Ge }, by, t.lo) }
        let x = self.less(by, t.lo);
        self.cmp(if not { CmpOp::Ge } else { CmpOp::Lt }, x, t.hi - t.lo + 1)
    }
    /// All of `sets` are from `lo` to `lo + 63`.
    fn look(&mut self, by: Value, lo: u64, sets: &[(u64, u64)], not: bool) -> Value {
        let word = sets.iter().fold(0u64, |w, s| w | (u64::MAX >> (63 - (s.1 - s.0))) << (s.0 - lo));
        let x = self.less(by, lo);
        let inside = self.cmp(if not { CmpOp::Ge } else { CmpOp::Lt }, x, 64);
        let by = if self.f.ty(x) == Ty::U64 { x } else { self.add(Op::Cast(x), Ty::U64) };
        let word = self.int(Ty::U64, word);
        let bits = self.add(plain(BinOp::Shr, word, by), Ty::U64);
        let one = self.int(Ty::U64, 1);
        let bit = self.add(plain(BinOp::And, bits, one), Ty::U64);
        let there = self.cmp(if not { CmpOp::Eq } else { CmpOp::Ne }, bit, 0);
        self.add(plain(if not { BinOp::Or } else { BinOp::And }, inside, there), Ty::Bool)
    }
}

impl New<'_> {
    /// Several numbers that all have to be 0, or all below the same power of two, are so if all their bits together are.
    fn as_one(&mut self, rest: &mut Vec<Value>, not: bool, ours: impl Fn(&Func, Value) -> bool) {
        let what = |f: &Func, v: Value| {
            let Op::Cmp { op, a, b } = f.node(v).op else { return None };
            let ty = f.ty(a);
            if !ty.is_int() || !ours(f, v) { return None }
            match (op, not, f.node(b).op) {
                (CmpOp::Eq, true, _) | (CmpOp::Ne, false, _) => Some((ty, 1)),
                (CmpOp::Lt, true, Op::Const(c)) | (CmpOp::Ge, false, Op::Const(c)) if !ty.is_signed() && c.is_power_of_two() => Some((ty, c)),
                _ => None,
            }
        };
        let mut i = 0;
        while i < rest.len() {
            let Some((ty, c)) = what(self.f, rest[i]) else { i += 1; continue };
            let all: Vec<Value> = rest[i..].iter().copied().filter(|&v| what(self.f, v) == Some((ty, c))).collect();
            // Where each needs an `^` first, as many comparisons are as good.
            let ready = |v: &Value| matches!(self.f.node(*v).op, Op::Cmp { op, b, .. } if matches!(op, CmpOp::Lt | CmpOp::Ge) || self.f.node(b).op == Op::Const(0));
            if all.len() < 2 || !all.iter().any(ready) { i += 1; continue }
            let mut bits = None;
            for &v in &all {
                let Op::Cmp { op, a, b } = self.f.node(v).op else { unreachable!() };
                let x = if matches!(op, CmpOp::Lt | CmpOp::Ge) || self.f.node(b).op == Op::Const(0) { a } else { self.add(plain(BinOp::Xor, a, b), ty) };
                bits = Some(match bits { None => x, Some(y) => self.add(plain(BinOp::Or, y, x), ty) });
            }
            let Some(bits) = bits else { unreachable!() };
            let one = match (c, not) {
                (1, true) => self.cmp(CmpOp::Eq, bits, 0),
                (1, false) => self.cmp(CmpOp::Ne, bits, 0),
                (_, true) => self.cmp(CmpOp::Lt, bits, c),
                (_, false) => self.cmp(CmpOp::Ge, bits, c),
            };
            rest.retain(|v| !all.contains(v));
            rest.insert(i, one);
            i += 1;
        }
    }
}

/// Returns whether anything changed.
pub fn among(f: &mut Func, x64: bool) -> bool {
    // ARM64 has an instruction that compares and joins, so few other things are better.
    let join = if x64 { 2 } else { 0 };
    let chain = |f: &Func, v: Value| match f.node(v) { Node { op: Op::Bin { op: op @ (BinOp::Or | BinOp::And), a, b, .. }, ty: Ty::Bool } => Some((*op, *a, *b)), _ => None };
    if !f.blocks.iter().flat_map(|b| &b.nodes).any(|&v| chain(f, v).is_some()) { return false }
    let mut uses = vec![0u8; f.nodes.len()];
    for bl in &f.blocks {
        for &v in &bl.nodes { f.node(v).op.operands(&f.pool, |u| uses[u.0 as usize] = uses[u.0 as usize].saturating_add(1)) }
        for_term(&bl.term, |u| uses[u.0 as usize] = uses[u.0 as usize].saturating_add(1));
    }
    // Conditions that are only a part of a larger one of the same kind, and of one of the other kind, where one range helps more
    let mut part = vec![false; f.nodes.len()];
    let mut nested = vec![false; f.nodes.len()];
    for &v in f.blocks.iter().flat_map(|b| &b.nodes) {
        let Some((op, x, y)) = chain(f, v) else { continue };
        for u in [x, y] {
            if uses[u.0 as usize] == 1 && let Some(c) = chain(f, u) { (if c.0 == op { &mut part } else { &mut nested })[u.0 as usize] = true }
        }
    }
    let mut consts = vec![];
    let mut changed = false;
    for b in 0..f.blocks.len() {
        let mut i = 0;
        while let Some(&v) = f.blocks[b].nodes.get(i) {
            i += 1;
            let Some((op, x, y)) = chain(f, v) else { continue };
            if part.get(v.0 as usize) != Some(&false) { continue }
            let not = op == BinOp::And;
            let (mut work, mut rest, mut groups) = (vec![y, x], vec![], Vec::<Group>::new());
            while let Some(u) = work.pop() {
                let single = uses.get(u.0 as usize) == Some(&1);
                match chain(f, u) {
                    Some((o, x, y)) if o == op && single => work.extend([y, x]),
                    _ => match if single { says(f, u, not, x64) } else { None } {
                        Some(Says { of, by, sets, cost }) => match groups.iter_mut().find(|g| g.of == of) {
                            Some(g) => {
                                if f.ty(by).bits() > f.ty(g.by).bits() { g.by = by }
                                g.sets.extend(sets);
                                g.from.push(u);
                                g.before += cost + join;
                            }
                            None => groups.push(Group { of, by, sets, from: vec![u], before: cost + join }),
                        },
                        None => rest.push(u),
                    },
                }
            }
            if rest.len() + groups.iter().map(|g| g.from.len()).sum::<usize>() > MOST { continue }
            let mut new = New { f, nodes: vec![], consts: std::mem::take(&mut consts) };
            for g in &mut groups {
                if g.from.len() == 1 { rest.append(&mut g.from); continue }
                let (top, most) = (mask(new.f.ty(g.of), u64::MAX), mask(new.f.ty(g.by), u64::MAX));
                let less = difference(most, x64);
                let signed = [g.by, g.of].into_iter().find(|&v| new.f.ty(v).is_signed() && new.f.ty(v).bits() == new.f.ty(g.by).bits());
                let mut tests = fewer(&mut g.sets);
                // Nothing is above `top`.
                for t in &mut tests { if t.hi == top { t.hi = most } }
                let cost: usize = tests.iter().map(|t| t.cost(most, less, signed.is_some()) + join).sum();
                let (lo, hi) = (g.sets[0].0, g.sets.iter().map(|s| s.1).max().unwrap_or(0));
                // Where all the others are next to each other, those are one test.
                let others = others(&g.sets, top).map(|(lo, hi)| Test { lo, hi: if hi == top { most } else { hi }, without: 0 }).filter(|t| t.cost(most, less, signed.is_some()) + join <= cost.min(g.before) + nested[v.0 as usize] as usize);
                let look = others.is_none() && x64 && cost > 11 && hi - lo < 64;
                if others.is_none() && !look && cost >= g.before || tests.iter().any(|t| t.lo == 0 && t.hi == most) { rest.append(&mut g.from); continue }
                let ty = unsigned(new.f.ty(g.by));
                let by = if ty == new.f.ty(g.by) { g.by } else { new.add(Op::Cast(g.by), ty) };
                if let Some(t) = others { rest.push(new.test(by, signed, t, !not)) } else if look { rest.push(new.look(by, lo, &g.sets, not)) } else { for t in tests { rest.push(new.test(by, signed, t, not)) } }
            }
            if x64 { new.as_one(&mut rest, not, |f, u| u.0 as usize >= uses.len() || uses[u.0 as usize] == 1 && matches!(f.node(u).op, Op::Cmp { .. })) }
            let New { mut nodes, consts: made, .. } = new;
            consts = made;
            if nodes.is_empty() { continue }
            changed = true;
            let mut all = rest.into_iter();
            let Some(mut one) = all.next() else { continue };
            let mut all = all.peekable();
            while let Some(u) = all.next() {
                let op = plain(op, one, u);
                if all.peek().is_none() { f.nodes[v.0 as usize].op = op; one = v; break }
                f.nodes.push(Node { op, ty: Ty::Bool });
                one = Value(f.nodes.len() as u32 - 1);
                nodes.push(one);
            }
            // A single test is made last, so it can stand in the place of the condition.
            if one != v { f.nodes[v.0 as usize].op = f.node(one).op; nodes.retain(|&u| u != one) }
            let more = nodes.len();
            f.blocks[b].nodes.splice(i - 1..i - 1, nodes);
            i += more;
        }
    }
    if changed {
        f.blocks[0].nodes.splice(0..0, consts);
        crate::clean::dead(f);
    }
    changed
}
