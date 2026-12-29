//! Run complete groups before a counted loop. Always leave at least one
//! scalar turn, so even values used directly after the loop keep their defs.
use crate::cfg::*;
use pon_ir::{BinOp, CmpOp, Ty};
use pon_ssa::{Block, BlockId, Edge, Func, Loc, Node, Op, Packet, Term, Value};

struct Count {
    index: Value, slot: usize, end: Value, loc: Loc, entry: u32, initial: Vec<Value>, next: Vec<Value>,
}

fn counted(f: &Func, h: usize, preds: &Preds) -> Option<Count> {
    let b = &f.blocks[h];
    let Term::Branch { cond, then, .. } = &b.term else { return None };
    let Op::Cmp { op: CmpOp::Lt, a: step, b: end } = f.node(*cond).op else { return None };
    let Op::Bin { op: BinOp::Add, a: index, b: one, trap: false, loc } = f.node(step).op else { return None };
    if f.ty(index) != Ty::Usize || f.node(one).op != Op::Const(1) || local(b, end) { return None }
    let slot = b.params.iter().position(|&v| v == index)?;
    if then.args[slot] != step || preds.of(h).len() != 2 { return None }
    let entry = *preds.of(h).iter().find(|&&e| e as usize / 2 != h)?;
    let initial = &edge(f, entry).args;
    if f.node(initial[slot]).op != Op::Const(0) { return None }
    Some(Count { index, slot, end, loc, entry, initial: initial.clone(), next: then.args.clone() })
}

fn local(b: &Block, v: Value) -> bool { b.params.contains(&v) || b.nodes.contains(&v) }

struct Build<'a> { f: &'a mut Func, at: usize, loc: Loc }
impl Build<'_> {
    fn put(&mut self, ty: Ty, op: Op) -> Value {
        let v = Value(self.f.nodes.len() as u32);
        self.f.nodes.push(Node { ty, op });
        let b = &mut self.f.blocks[self.at];
        if op == Op::Param { b.params.push(v) } else { b.nodes.push(v) }
        v
    }
    fn constant(&mut self, n: u64) -> Value {
        let entry = &self.f.blocks[0];
        if let Some(&v) = entry.nodes.iter().find(|&&v| self.f.ty(v) == Ty::Usize && self.f.node(v).op == Op::Const(n)) { return v }
        let at = self.at;
        self.at = 0;
        let v = self.put(Ty::Usize, Op::Const(n));
        self.at = at;
        v
    }
    fn bin(&mut self, op: BinOp, a: Value, b: Value) -> Value {
        self.put(self.f.ty(a), Op::Bin { op, a, b, trap: false, loc: self.loc })
    }
    fn lt(&mut self, a: Value, b: Value) -> Value { self.put(Ty::Bool, Op::Cmp { op: CmpOp::Lt, a, b }) }
}

// Byte increment of a linear address. Compute it once per group and use
// immediate offsets for the other loads. Arithmetic wraps at pointer width.
fn strides(f: &Func, b: &Block, i: Value) -> Vec<(Value, u64)> {
    let mut out = vec![(i, 1u64)];
    for &v in &b.nodes {
        let get = |x| if local(b, x) { out.iter().find(|p| p.0 == x).map(|p| p.1) } else { Some(0) };
        if f.ty(v) != Ty::Usize { continue }
        if let Op::Bin { op, a, b, trap: false, .. } = f.node(v).op && let Some(x) = get(a) {
            let d = match (op, f.node(b).op) {
                (BinOp::Add, _) => if let Some(y) = get(b) { x.wrapping_add(y) } else { continue },
                (BinOp::Mul, Op::Const(y)) => x.wrapping_mul(y),
                (BinOp::Shl, Op::Const(y)) => x.wrapping_shl(y as u32),
                _ => continue,
            };
            out.push((v, d));
        }
    }
    out
}

fn covered(b: &Block, c: &Count, op: Op) -> Option<Value> {
    if let Op::Bounds { index, len, .. } = op && index == c.index && !local(b, len) { Some(len) } else { None }
}

fn unroll(g: &mut Build, b: &Block, c: &Count, mut args: Vec<Value>, width: usize) -> Vec<Value> {
    let stride = strides(g.f, b, c.index);
    let mut first = vec![];
    for lane in 0..width {
        let mut map: Vec<_> = b.params.iter().copied().zip(args).collect();
        let lookup = |m: &[(Value, Value)], x| m.iter().find(|p| p.0 == x).map_or(x, |p| p.1);
        for &v in &b.nodes {
            let Node { ty, mut op } = *g.f.node(v);
            if covered(b, c, op).is_some() { continue }
            let old = op;
            map_operands(&mut op, &mut [], |x| lookup(&map, x));
            if lane != 0 && let Op::Load { addr, off } = old
                && let Some(&(_, d)) = stride.iter().find(|p| p.0 == addr)
                && let Ok(off) = i32::try_from(off as i128 + d as i128 * lane as i128) {
                op = Op::Load { addr: lookup(&first, addr), off };
            }
            map.push((v, g.put(ty, op)));
        }
        args = c.next.iter().map(|&x| lookup(&map, x)).collect();
        if lane == 0 { first = map }
    }
    args
}

pub fn group(f: &mut Func) -> bool {
    let n = f.blocks.len();
    let mut preds = None;
    let mut budget = 256;
    for h in 1..n {
        let b = &f.blocks[h];
        if !matches!(&b.term, Term::Branch { then, .. } if then.to.0 as usize == h)
            || b.nodes.len() > 20 || b.params.len() > 2 { continue }
        let Some(c) = counted(f, h, preds.get_or_insert_with(|| Preds::new(f))) else { continue };
        let vector = plan(f, b, &c);
        if vector.is_none() && (!b.nodes.iter().any(|&v| f.ty(v) == Ty::F64 && matches!(f.node(v).op, Op::Bin { op: BinOp::Add, .. }))
            || !b.nodes.iter().any(|&v| matches!(f.node(v).op, Op::Load { .. }))
            || !b.nodes.iter().all(|&v| matches!(f.node(v).op, Op::Load { .. } | Op::Bin { trap: false, .. } | Op::Bounds { .. } | Op::Cmp { .. }))) { continue }
        let width = if let Some(p) = &vector { p.packets(f, b, &c) * 16 / p.lane.size() as usize } else if b.nodes.iter().any(|&v| matches!(f.node(v).op, Op::Bounds { .. })) { 4 } else { 8 };
        let cost = if vector.is_some() { 32 } else { width * b.nodes.len() + 16 };
        if cost > budget || matches!(f.node(c.end).op, Op::Const(x) if x < 16) { continue }
        budget -= cost;
        let b = b.clone();
        let guard = f.blocks.len();
        let body = BlockId(guard as u32 + 1);
        let tail = BlockId(h as u32);
        let entry = edges_mut(&mut f.blocks[c.entry as usize / 2].term).nth(c.entry as usize % 2).unwrap();
        entry.to = BlockId(guard as u32);
        entry.args.clear();
        for _ in 0..2 { f.blocks.push(Block { params: vec![], nodes: vec![], term: Term::Unreachable, loop_depth: 0 }) }
        let mut g = Build { f, at: guard, loc: c.loc };
        let mut end = c.end;
        for &v in &b.nodes {
            if let Some(len) = covered(&b, &c, g.f.node(v).op) {
                let cond = g.lt(len, end);
                end = g.put(Ty::Usize, Op::Select { cond, a: len, b: end });
            }
        }
        let step = g.constant(width as u64);
        // A group and a turn for the tail, in the form that `pon_emit` expects.
        let least = g.constant(width as u64 + 1);
        let cond = g.put(Ty::Bool, Op::Cmp { op: CmpOp::Ge, a: end, b: least });
        let cond = if let Some(p) = &vector { p.guard(&mut g, cond) } else { cond };
        let stop = g.bin(BinOp::Sub, end, step);
        g.f.blocks[guard].term = Term::Branch { cond, then: Edge { to: body, args: c.initial.clone() }, els: Edge { to: tail, args: c.initial.clone() } };
        g.at += 1;
        let args: Vec<_> = b.params.iter().map(|&v| g.put(g.f.ty(v), Op::Param)).collect();
        let i = args[c.slot];
        let mut args = if let Some(p) = vector { p.emit(&mut g, &c, args, width) } else { unroll(&mut g, &b, &c, args, width) };
        let next = g.bin(BinOp::Add, i, step);
        args[c.slot] = next;
        let cond = g.lt(next, stop);
        g.f.blocks[g.at].term = Term::Branch { cond, then: Edge { to: body, args: args.clone() }, els: Edge { to: tail, args } };
    }
    if f.blocks.len() == n { return false }
    reorder(f);
    crate::clean::dead(f);
    true
}

// A map has one store and no carried value. A reduction has one carried
// integer and no store. Accept only addresses base + index * sizeof(lane).
struct Plan { kind: Packet, lane: Ty, base: Value, other: Option<Value>, right: Option<Value> }

fn plan(f: &Func, b: &Block, c: &Count) -> Option<Plan> {
    use Packet::*;
    let mut store = None;
    for &v in &b.nodes {
        let op = f.node(v).op;
        match op {
            Op::Store { addr, off: 0, a } if store.is_none() => store = Some((addr, a)),
            Op::Bounds { .. } if covered(b, c, op).is_some() => {}
            Op::Load { .. } | Op::Cast(_) | Op::Cmp { .. } | Op::Select { .. } => {}
            Op::Bin { trap: false, .. } if !op.has_effect(f.ty(v)) => {}
            _ => return None,
        }
    }
    let base = |addr: Value, lane: Ty| {
        let Op::Bin { op: BinOp::Add, a, b: offset, trap: false, .. } = f.node(addr).op else { return None };
        if local(b, a) { return None }
        if lane == Ty::U8 { return (offset == c.index).then_some(a) }
        if lane.bits() < 32 { return None }
        let Op::Bin { op: BinOp::Shl, a: i, b: shift, trap: false, .. } = f.node(offset).op else { return None };
        (i == c.index && f.node(shift).op == Op::Const(lane.size().ilog2() as u64)).then_some(a)
    };
    let source = |x| {
        let Op::Load { addr, off: 0 } = f.node(x).op else { return None };
        base(addr, f.ty(x))
    };
    if let Some((addr, x)) = store {
        if b.params.len() != 1 { return None }
        let lane = f.ty(x);
        if lane.bits() < 32 { return None }
        let mut p = Plan { kind: Fill, lane, base: base(addr, lane)?, other: Some(x), right: None };
        if !local(b, x) { return Some(p) }
        if let Some(from) = source(x) {
            p.kind = Copy;
            p.other = Some(from);
        } else {
            let Op::Bin { op, a, b, trap: false, .. } = f.node(x).op else { return None };
            match op {
                BinOp::Add | BinOp::Sub | BinOp::And | BinOp::Or | BinOp::Xor => {}
                BinOp::Mul if lane.bits() == 32 || lane == Ty::F64 => {}
                BinOp::Div if lane == Ty::F64 => {}
                _ => return None,
            }
            p.kind = Zip(op);
            p.other = Some(source(a)?);
            p.right = Some(source(b)?);
        }
        return Some(p)
    }
    if b.params.len() != 2 { return None }
    let acc = b.params[1 - c.slot];
    let out = f.ty(acc);
    if !out.is_int() || out.bits() < 32 { return None }
    let other = |a, b| if a == acc { Some(b) } else if b == acc { Some(a) } else { None };
    let count = |cond| {
        let Op::Cmp { op, a, b: rhs } = f.node(cond).op else { return None };
        let ty = f.ty(a);
        if !(ty.is_int() && ty.bits() == 32 || ty == Ty::U8 && matches!(op, CmpOp::Eq | CmpOp::Ne)) { return None }
        if !local(b, rhs) { Some((Count(op), a, Some(rhs))) }
        else if !local(b, a) {
            use CmpOp::*;
            Some((Count(match op { Lt => Gt, Gt => Lt, Le => Ge, Ge => Le, _ => op }), rhs, Some(a)))
        } else { None }
    };
    let (kind, x, scalar) = match f.node(c.next[1 - c.slot]).op {
        Op::Bin { op: BinOp::Add, a, b: rhs, trap: false, .. } => {
            let x = other(a, rhs)?;
            match f.node(x).op {
                Op::Cast(y) if f.ty(y) == Ty::U32 && matches!(out, Ty::U64 | Ty::Usize) => (Sum, y, None),
                Op::Cast(y) if f.ty(y) == Ty::Bool => count(y)?,
                _ => (Sum, x, None),
            }
        }
        Op::Select { cond, a, b } if b == acc && matches!(f.node(a).op,
            Op::Bin { op: BinOp::Add, a, b, trap: false, .. } if other(a, b).is_some_and(|v| f.node(v).op == Op::Const(1))) => count(cond)?,
        Op::Select { cond, a, b } if out.bits() == 32 => {
            let x = other(a, b)?;
            let Op::Cmp { op: CmpOp::Lt | CmpOp::Le, a: l, b: r } = f.node(cond).op else { return None };
            if other(l, r)? != x { return None }
            (if a == l { Min } else { Max }, x, None)
        }
        _ => return None,
    };
    Some(Plan { kind, lane: f.ty(x), base: source(x)?, other: scalar, right: None })
}

impl Plan {
    // Widen several packets into the same pair of sums before moving the
    // result back to an integer register. Leave short loops scalar.
    fn packets(&self, f: &Func, b: &Block, c: &Count) -> usize {
        if self.kind == Packet::Sum && self.lane == Ty::U32 && f.ty(b.params[1 - c.slot]).bits() == 64 { 8 } else { 1 }
    }

    fn guard(&self, g: &mut Build, mut cond: Value) -> Value {
        // Only a write reaching a later read in this group can change the
        // result. Unsigned subtraction also accepts a destination below the source.
        if matches!(self.kind, Packet::Copy | Packet::Zip(_)) {
            let bytes = g.constant(16);
            for src in self.other.into_iter().chain(self.right) {
                if src == self.base { continue }
                let delta = g.bin(BinOp::Sub, self.base, src);
                let ok = g.put(Ty::Bool, Op::Cmp { op: CmpOp::Ge, a: delta, b: bytes });
                cond = g.bin(BinOp::And, cond, ok);
            }
        }
        cond
    }

    fn emit(&self, g: &mut Build, c: &Count, mut args: Vec<Value>, width: usize) -> Vec<Value> {
        let i = args[c.slot];
        let size = g.constant(self.lane.size() as u64);
        let offset = g.bin(BinOp::Mul, i, size);
        let a = g.bin(BinOp::Add, self.base, offset);
        let b = match self.kind {
            Packet::Copy | Packet::Zip(_) => Some(g.bin(BinOp::Add, self.other.unwrap(), offset)),
            _ => self.other,
        };
        let right = self.right.map(|x| g.bin(BinOp::Add, x, offset));
        let ty = if self.kind.stores() { Ty::Unit } else { g.f.ty(args[1 - c.slot]) };
        let mut v = g.put(ty, Op::Packet { kind: self.kind, lane: self.lane, a, b, c: right });
        for k in 1..width * self.lane.size() as usize / 16 {
            let off = g.constant((16 * k) as u64);
            let addr = g.bin(BinOp::Add, a, off);
            let part = g.put(ty, Op::Packet { kind: self.kind, lane: self.lane, a: addr, b, c: right });
            v = g.bin(BinOp::Add, v, part);
        }
        if !self.kind.stores() {
            let acc = args[1 - c.slot];
            args[1 - c.slot] = if matches!(self.kind, Packet::Min | Packet::Max) {
                let cond = g.lt(v, acc);
                let (a, b) = if self.kind == Packet::Min { (v, acc) } else { (acc, v) };
                g.put(ty, Op::Select { cond, a, b })
            } else { g.bin(BinOp::Add, acc, v) };
        }
        args
    }
}
