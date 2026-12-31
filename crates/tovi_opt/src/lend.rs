//! A value that a loop works on and that a function only looks at later, such
//! as a state that is printed at the end, need not stay in memory for that:
//! the call gets a copy, and `promote` can turn the slot itself into values.
//!
//! The function must neither write to the place nor keep its address. The copy
//! must be cheap next to the loop, so the call is outside of it.
use crate::cfg::*;
use crate::mem::Lent;
use tovi_ir::{BinOp, SlotId, Ty};
use tovi_ssa::{Func, Node, Op, Value};

/// Bytes worth copying, which is about what fits into registers.
const MAX_SIZE: u32 = 64;

/// Returns whether anything changed.
pub fn lend(f: &mut Func, lent: &[Lent]) -> bool {
    if f.slots.is_empty() || !f.slots.iter().any(|s| s.size <= MAX_SIZE)
        || !f.blocks.iter().enumerate().any(|(b, bl)| bl.term.edges().any(|e| e.to.0 as usize <= b)) {
        return false;
    }
    // A call that is given the address of a slot: block, call, slot.
    let mut calls: Vec<(u32, Value, u32)> = vec![];
    let mut of = vec![NONE; f.nodes.len()];
    let mut good: Vec<bool> = f.slots.iter().map(|s| s.size <= MAX_SIZE).collect();
    let mut used: Vec<(u32, u32)> = vec![];
    for (b, bl) in f.blocks.iter().enumerate() {
        for &v in &bl.nodes {
            let op = f.node(v).op;
            let mut escape = |u: Value| if of[u.0 as usize] != NONE { good[of[u.0 as usize] as usize] = false };
            match op {
                Op::SlotAddr(s) => of[v.0 as usize] = s.0,
                Op::Load { addr, .. } => used.push((of[addr.0 as usize], b as u32)),
                Op::Store { addr, a, .. } => { escape(a); used.push((of[addr.0 as usize], b as u32)) }
                Op::Copy { to, from, .. } => used.extend([(of[to.0 as usize], b as u32), (of[from.0 as usize], b as u32)]),
                Op::Bin { op: BinOp::Add, a, b, .. } if matches!(f.node(b).op, Op::Const(_)) => of[v.0 as usize] = of[a.0 as usize],
                Op::Call { callee, args, .. } => {
                    let l = lent.iter().find(|l| l.sym == callee);
                    for (i, &a) in f.args(args).iter().enumerate() {
                        let s = of[a.0 as usize];
                        if s == NONE { continue }
                        let looks = l.is_some_and(|l| i < 32 && l.kept >> i & 1 == 0 && l.fixed.contains(&(i as u32, f.slots[s as usize].size)));
                        if looks && matches!(f.node(a).op, Op::SlotAddr(_)) { calls.push((b as u32, v, s)) } else { good[s as usize] = false }
                    }
                }
                op => op.operands(&f.pool, escape),
            }
        }
        for_term(&bl.term, |u| if of[u.0 as usize] != NONE { good[of[u.0 as usize] as usize] = false });
    }
    calls.retain(|c| good[c.2 as usize]);
    if calls.is_empty() { return false }
    let n = f.blocks.len();
    let preds = Preds::new(f);
    let dom = Dom::new(n, &preds);
    let loops = Loops::new(n, &preds, &dom);
    let depth = |b: u32| { let l = loops.of[b as usize]; if l == NONE { 0 } else { loops.depth[l as usize] } };
    let mut deep = vec![0; f.slots.len()];
    for (s, b) in used { if s != NONE { deep[s as usize] = depth(b).max(deep[s as usize]) } }
    for &(b, _, s) in &calls { if depth(b) >= deep[s as usize] { good[s as usize] = false } }
    calls.retain(|c| good[c.2 as usize]);
    calls.dedup();
    let mut first = vec![];
    for &(b, call, s) in &calls {
        let node = |f: &mut Func, op: Op, ty: Ty| { f.nodes.push(Node { op, ty }); Value(f.nodes.len() as u32 - 1) };
        let slot = f.slots[s as usize];
        f.slots.push(slot);
        let to = node(f, Op::SlotAddr(SlotId(f.slots.len() as u32 - 1)), Ty::Usize);
        let from = node(f, Op::SlotAddr(SlotId(s)), Ty::Usize);
        first.extend([to, from]);
        let copy = node(f, Op::Copy { to, from, size: slot.size, align: slot.align }, Ty::Unit);
        let mut op = f.node(call).op;
        map_operands(&mut op, &mut f.pool, |u| if of.get(u.0 as usize) == Some(&s) { to } else { u });
        f.nodes[call.0 as usize].op = op;
        let nodes = &mut f.blocks[b as usize].nodes;
        if let Some(at) = nodes.iter().position(|&v| v == call) { nodes.insert(at, copy) }
    }
    f.blocks[0].nodes.splice(0..0, first);
    !calls.is_empty()
}
