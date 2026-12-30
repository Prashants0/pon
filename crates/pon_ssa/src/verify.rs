//! Structural checks, run after every pass in tests.
use crate::*;

/// A Landing is for all in its block that can panic. That is one instruction, or none
/// if the optimizer could do without it.
pub fn landings(f: &Func) -> Result<(), String> {
    let landing = |v: Value| matches!(f.node(v).op, Op::CallC { f: CFn::Landing, .. });
    for (b, bl) in f.blocks.iter().enumerate() {
        let ends = matches!(bl.term, Term::Branch { cond, .. } if landing(cond));
        if bl.nodes.iter().filter(|&&v| landing(v)).count() != ends as usize { return Err(format!("b{b}: a Landing that does not end its block")) }
        if ends && bl.nodes.iter().filter(|&&v| f.panics(v)).count() > 1 { return Err(format!("b{b}: an instruction with the Landing of another")) }
    }
    Ok(())
}

pub fn verify(f: &Func) -> Result<(), String> {
    let n = f.blocks.len();
    if n == 0 { return Err("no blocks".into()); }
    // Position of each definition: (block, index); parameters come first.
    let mut def = vec![None; f.nodes.len()];
    for (b, bl) in f.blocks.iter().enumerate() {
        for (i, &v) in bl.params.iter().chain(&bl.nodes).enumerate() {
            let node = f.nodes.get(v.0 as usize).ok_or_else(|| format!("b{b}: {v:?} does not exist"))?;
            if (node.op == Op::Param) != (i < bl.params.len()) { return Err(format!("b{b}: {v:?} is in the wrong list")); }
            if def[v.0 as usize].replace((b, i)).is_some() { return Err(format!("{v:?} is listed twice")); }
        }
        for e in bl.term.edges() {
            let to = f.blocks.get(e.to.0 as usize).ok_or_else(|| format!("b{b}: edge to a missing block"))?;
            if e.to.0 == 0 { return Err(format!("b{b}: edge to the entry block")); }
            if to.params.len() != e.args.len() { return Err(format!("b{b}: wrong argument count for {:?}", e.to)); }
        }
    }
    // Dominators by iteration over the given order.
    let mut preds = vec![vec![]; n];
    for (b, bl) in f.blocks.iter().enumerate() { for e in bl.term.edges() { preds[e.to.0 as usize].push(b); } }
    let mut idom = vec![usize::MAX; n];
    idom[0] = 0;
    let mut changed = true;
    while changed {
        changed = false;
        for b in 1..n {
            let mut new = usize::MAX;
            for &p in &preds[b] {
                if idom[p] == usize::MAX { continue; }
                if new == usize::MAX { new = p; continue; }
                let (mut x, mut y) = (p, new);
                while x != y {
                    // Valid because dominators precede what they dominate.
                    while x > y { if idom[x] >= x { return Err(format!("b{x}: does not follow its dominator")); } x = idom[x]; }
                    while y > x { if idom[y] >= y { return Err(format!("b{y}: does not follow its dominator")); } y = idom[y]; }
                }
                new = x;
            }
            if new != usize::MAX && idom[b] != new { idom[b] = new; changed = true; }
        }
    }
    for b in 1..n {
        if idom[b] == usize::MAX { return Err(format!("b{b}: unreachable")); }
        if idom[b] >= b { return Err(format!("b{b}: does not follow its dominator")); }
    }
    landings(f)?;
    if let Some(s) = f.slots.iter().find(|s| !matches!(s.align, 1 | 2 | 4 | 8 | 16)) { return Err(format!("bad alignment in {s:?}")); }
    let usable = |v: Value, b: usize, i: usize| -> Result<Ty, String> {
        let Some(&Some((db, di))) = def.get(v.0 as usize) else { return Err(format!("b{b}: use of undefined {v:?}")) };
        let ok = if db == b { di < i } else { let mut x = b; while x > db { x = idom[x]; } x == db };
        if ok { Ok(f.ty(v)) } else { Err(format!("b{b}: {v:?} does not dominate its use")) }
    };
    for (b, bl) in f.blocks.iter().enumerate() {
        for (k, &v) in bl.nodes.iter().enumerate() {
            let (i, node) = (bl.params.len() + k, f.node(v));
            if let Op::Call { args, .. } | Op::CallAt { args } = node.op {
                if (args.start + args.len) as usize > f.pool.len() { return Err(format!("{v:?}: bad argument range")); }
                let floats = f.args(args).iter().filter(|&&a| f.nodes.get(a.0 as usize).is_some_and(|n| n.ty.is_float())).count();
                if floats > 8 || args.len as usize - floats > 8 { return Err(format!("{v:?}: too many arguments")); }
            }
            if let Op::CallC { args, .. } | Op::Atomic { args, .. } = node.op && args.start as usize + args.len as usize > f.pool.len() { return Err(format!("{v:?}: bad argument range")); }
            let mut bad = None;
            node.op.operands(&f.pool, |u| if let Err(e) = usable(u, b, i) { bad.get_or_insert(e); });
            if let Some(e) = bad { return Err(e); }
            let mut vectors = node.ty.is_vector();
            let mut apart = false;
            node.op.operands(&f.pool, |u| if f.ty(u).is_vector() { vectors = true; apart |= def[u.0 as usize].is_some_and(|d| d.0 != b) });
            if apart { return Err(format!("b{b}: {v:?} uses a vector of another block")); }
            if vectors && !matches!(node.op, Op::Join { .. } | Op::Half { .. } | Op::Load { .. } | Op::Store { .. } | Op::Neg { .. } | Op::Float { op: FloatOp::Sqrt, .. }
                | Op::Bin { op: BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div, .. }) { return Err(format!("b{b}: {v:?} cannot work on vectors: {node:?}")); }
            let t = |u| f.ty(u);
            let ok = match node.op {
                Op::Param => false,
                Op::Const(c) => node.ty != Ty::Unit && (node.ty.bits() == 64 || c >> node.ty.bits() == 0),
                Op::Bin { op: BinOp::Shl | BinOp::Shr, a, b, .. } => node.ty.is_int() && t(a) == node.ty && t(b) == Ty::U64,
                Op::Bin { op: BinOp::And | BinOp::Or | BinOp::Xor, a, b, .. } => !matches!(node.ty, Ty::Unit | Ty::F32 | Ty::F64) && t(a) == node.ty && t(b) == node.ty,
                Op::Bin { a, b, trap, .. } if node.ty.is_float() => !trap && t(a) == node.ty && t(b) == node.ty,
                Op::MulHi { .. } if node.ty.bits() < 32 => false,
                Op::Bin { a, b, .. } | Op::MulHi { a, b } | Op::DivUnchecked { a, b } | Op::RemUnchecked { a, b } =>
                    node.ty.is_int() && t(a) == node.ty && t(b) == node.ty,
                Op::Cmp { a, b, .. } => node.ty == Ty::Bool && t(a) == t(b) && t(a) != Ty::Unit,
                Op::Not(a) => !matches!(node.ty, Ty::Unit | Ty::F32 | Ty::F64) && t(a) == node.ty,
                Op::Neg { a, trap, .. } => (node.ty.is_signed() || node.ty.is_float() && !trap) && t(a) == node.ty,
                Op::Float { a, .. } => node.ty.is_float() && t(a) == node.ty,
                Op::Join { a, b } => t(a) == t(b) && t(a).twice() == Some(node.ty),
                Op::Half { a, .. } => node.ty.twice() == Some(t(a)),
                Op::Fma { a, b, c } => node.ty.is_float() && t(a) == node.ty && t(b) == node.ty && t(c) == node.ty,
                Op::Bit { op, a } => t(a).is_int() && !(t(a).is_signed() && t(a).bits() < 32) && match op {
                    BitOp::LeadingZeros | BitOp::TrailingZeros | BitOp::CountOnes => node.ty == Ty::U32,
                    BitOp::SwapBytes | BitOp::ReverseBits => node.ty == t(a),
                },
                Op::Rotate { a, b, .. } => node.ty.is_int() && !(node.ty.is_signed() && node.ty.bits() < 32) && t(a) == node.ty && t(b) == Ty::U32,
                Op::Cast(a) => t(a) != Ty::Unit && match (t(a), node.ty) {
                    (from, Ty::Bool) => from == Ty::Bool,
                    (from, to) if to.is_float() => from != Ty::Bool,
                    (from, to) => to != Ty::Unit && !(from == Ty::Bool && to.is_float()),
                },
                Op::Bits(a) => t(a).is_float() != node.ty.is_float() && (t(a).is_int() || node.ty.is_int()) && t(a).size() == node.ty.size(),
                Op::Select { cond, a, b } => t(cond) == Ty::Bool && t(a) == node.ty && t(b) == node.ty && node.ty != Ty::Unit,
                Op::Call { .. } => true,
                Op::CallAt { args } => f.args(args).last().is_some_and(|&a| t(a) == Ty::Usize),
                Op::FnAddr(_) => node.ty == Ty::Usize,
                Op::Atomic { op, ty, args } => op.ret(ty) == node.ty && op.valid(ty, &f.args(args).iter().map(|&v| t(v)).collect::<Vec<_>>()),
                Op::CallC { f: c, args } => {
                    let (params, ret) = c.sig();
                    ret == node.ty && f.args(args).iter().map(|&a| t(a)).eq(params.iter().copied())
                }
                Op::SlotAddr(s) => node.ty == Ty::Usize && (s.0 as usize) < f.slots.len(),
                Op::StrAddr(s) => node.ty == Ty::Usize && (s as usize) < f.strs.len(),
                Op::TableAddr(n) => node.ty == Ty::Usize && (n as usize) < f.tables.len(),
                Op::Load { addr, .. } => node.ty != Ty::Unit && t(addr) == Ty::Usize,
                Op::Store { addr, a, .. } => t(a) != Ty::Unit && t(addr) == Ty::Usize,
                Op::Vector { bytes, e, store, lane, a, b, c } =>
                    (matches!(bytes, 16 | 32 | 64) || !store && (bytes == 8 && lane.bits() == 8
                        || bytes == 128 && e.0.contains(&crate::Lane::Index))) && t(a) == Ty::Usize &&
                    node.ty == if store { Ty::Unit } else { lane } && e.valid(lane, store, Some(t(b)), Some(t(c))),
                Op::Packet { kind, lane, a, b } => {
                    let (b, ptr) = (b.map(t), Some(Ty::Usize));
                    let out = node.ty;
                    let byte_count = lane.is_int() && lane.bits() == 8 && matches!(kind, Packet::Count(_));
                    t(a) == Ty::Usize && (lane.bits() >= 32 || byte_count) && match kind {
                        Packet::Sum => lane.is_int() && b.is_none() &&
                            (lane == out || lane == Ty::U32 && matches!(out, Ty::U64 | Ty::Usize)),
                        Packet::Min | Packet::Max => lane.is_int() && lane.bits() == 32 && out == lane && b.is_none(),
                        Packet::Count(_) => lane.is_int() && lane.bits() <= 64 && out.is_int() && out.bits() >= 32 && b == Some(lane),
                        Packet::Fill => out == Ty::Unit && b == Some(lane),
                        Packet::Copy => out == Ty::Unit && b == ptr,
                    }
                }
                Op::Copy { to, from, align, .. } => t(to) == Ty::Usize && t(from) == Ty::Usize && matches!(align, 1 | 2 | 4 | 8 | 16),
                Op::Bounds { index, len, .. } => t(index) == Ty::Usize && t(len) == Ty::Usize,
                Op::PrintFixed { a, .. } => t(a) == Ty::F64,
                Op::Format { a, buf, .. } => node.ty == Ty::Usize && t(a) != Ty::Unit && t(buf) == Ty::Usize,
                Op::FormatFixed { a, buf, .. } => node.ty == Ty::Usize && t(a) == Ty::F64 && t(buf) == Ty::Usize,
                Op::PanicBytes { addr, len, .. } | Op::PrintBytes { addr, len } => t(addr) == Ty::Usize && t(len) == Ty::Usize,
                Op::PrintStr(s) => (s as usize) < f.strs.len(),
                Op::PrintVal(a) => t(a) != Ty::Unit,
            };
            if !ok { return Err(format!("b{b}: {v:?} is badly typed: {node:?}")); }
        }
        let end = bl.params.len() + bl.nodes.len();
        for e in bl.term.edges() {
            for (&a, &p) in e.args.iter().zip(&f.blocks[e.to.0 as usize].params) {
                if f.ty(p).is_vector() { return Err(format!("b{b}: the vector {a:?} leaves its block")); }
                if usable(a, b, end)? != f.ty(p) { return Err(format!("b{b}: argument {a:?} has the wrong type")); }
            }
        }
        match &bl.term {
            Term::Branch { cond, .. } if usable(*cond, b, end)? != Ty::Bool => return Err(format!("b{b}: condition is not Bool")),
            Term::Return(None) if f.ret != Ty::Unit => return Err(format!("b{b}: missing return value")),
            Term::Return(Some(v)) if usable(*v, b, end)? != f.ret => return Err(format!("b{b}: wrong return type")),
            Term::Panic { msg, .. } if *msg as usize >= f.strs.len() => return Err(format!("b{b}: missing message")),
            _ => {}
        }
    }
    Ok(())
}
