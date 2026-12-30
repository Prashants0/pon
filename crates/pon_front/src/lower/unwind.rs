//! Give each instruction that can panic a second successor. A Landing
//! branches in the IR, but is only a return-PC table entry in machine code.
use pon_ir::*;

fn operands(i: &mut Inst, mut visit: impl FnMut(&mut Value)) {
    use Inst::*;
    match i {
        Const { .. } | Checked | Get(_) | SlotAddr(_) | FnAddr(_) | TableAddr(_) | StrAddr(_) | PrintStr(_) => {}
        Set(_, a) | Not { a, .. } | Neg { a, .. } | Cast { a, .. } | Float { a, .. } | Bit { a, .. }
        | Load { addr: a, .. } | PrintVal { a, .. } | PrintFixed { a, .. } => visit(a),
        Bin { a, b, .. } | Cmp { a, b, .. } | Rotate { a, b, .. } | MulHi { a, b, .. }
        | Store { addr: b, a, .. } | Copy { from: a, to: b, .. } | Bounds { index: a, len: b, .. }
        | PrintBytes { addr: a, len: b } | Format { buf: b, a, .. } | FormatFixed { buf: b, a, .. }
        | PanicBytes { addr: a, len: b, .. } => { visit(a); visit(b) }
        Fma { a, b, c, .. } => { visit(a); visit(b); visit(c) }
        Call { args, .. } | CallAt { args, .. } => args.iter_mut().for_each(visit),
        CallC { args, .. } | Atomic { args, .. } => args.iter_mut().for_each(visit),
    }
}
fn result(i: &Inst, locals: &[Ty]) -> Ty {
    use Inst::*;
    match *i {
        Get(l) => locals[l.0 as usize],
        Checked | Cmp { .. } => Ty::Bool,
        Bit { op: BitOp::LeadingZeros | BitOp::TrailingZeros | BitOp::CountOnes, .. } => Ty::U32,
        Bit { ty, .. } | Const { ty, .. } | Bin { ty, .. } | Not { ty, .. } | Neg { ty, .. }
        | Fma { ty, .. } | Float { ty, .. } | Rotate { ty, .. } | MulHi { ty, .. } | Load { ty, .. }
        | Cast { to: ty, .. } | Call { ret: ty, .. } | CallAt { ret: ty, .. } => ty,
        CallC { f, .. } => f.sig().1,
        Atomic { op, ty, .. } => op.ret(ty),
        SlotAddr(_) | FnAddr(_) | TableAddr(_) | StrAddr(_) | Format { .. } | FormatFixed { .. } => Ty::Usize,
        _ => unreachable!("instruction has no value"),
    }
}

fn term(t: &mut Term, mut visit: impl FnMut(&mut Value)) {
    if let Term::Branch { cond: v, .. } | Term::Return(Some(v)) = t { visit(v) }
}

// Values are block-local. Save only those used past the new end of a block.
// Keep original block numbers, appending the continuations.
pub(super) fn split(f: &mut IrFn, sites: &[(u32, BlockId)], labels: &[u32]) {
    let mut old = std::mem::take(&mut f.insts);
    let mut last = vec![0; old.len()];
    for (i, inst) in old.iter_mut().enumerate() {
        let mut lost = false;
        operands(inst, |v| match last.get_mut(v.0 as usize) { Some(at) => *at = i as u32, None => lost = true });
        assert!(!lost, "{:?}: {inst:?} at {i} needs a value that there is none of", f.sym);
    }
    for b in &mut f.blocks { term(&mut b.term, |v| last[v.0 as usize] = b.end) }
    let mut map = vec![Value(0); old.len()];
    let mut saved = vec![None; old.len()];
    let mut sites = sites.iter().copied().peekable();
    let mut iter = old.into_iter();
    let out = &mut f.insts;
    for b in 0..f.blocks.len() {
        let mut block = f.blocks[b].clone();
        let mut at = b;
        let mut start = block.start;
        let mut other = false;
        block.start = out.len() as u32;
        let read = |v: &mut Value, out: &mut Vec<Inst>, start: u32, saved: &[Option<Local>], map: &[Value]| {
            let i = v.0 as usize;
            if v.0 >= start { *v = map[i] } else {
                *v = Value(out.len() as u32);
                out.push(Inst::Get(saved[i].unwrap()));
            }
        };
        for j in start..block.end {
            let mut i = iter.next().unwrap();
            // A Landing is for all that can panic in its block. What came before
            // and has no pad goes to a block of its own.
            if i.can_panic() {
                if other && sites.peek().is_some_and(|s| s.0 == j) {
                    let end = out.len() as u32;
                    let next = BlockId(f.blocks.len() as u32);
                    f.blocks[at] = Block { start: block.start, end, term: Term::Jump(next), loop_depth: block.loop_depth };
                    at = next.0 as usize;
                    f.blocks.push(block.clone());
                    block.start = end;
                    start = j;
                }
                other = true;
            }
            operands(&mut i, |v| read(v, out, start, &saved, &map));
            let value = Value(out.len() as u32);
            map[j as usize] = value;
            out.push(i);
            let Some(&(stop, pad)) = sites.peek() else { continue };
            if last[j as usize] > stop || last[j as usize] == stop && j < stop {
                let local = Local(f.locals.len() as u32);
                f.locals.push(result(out.last().unwrap(), &f.locals));
                saved[j as usize] = Some(local);
                out.push(Inst::Set(local, value));
            }
            if j == stop {
                sites.next();
                let cond = Value(out.len() as u32);
                out.push(Inst::CallC { f: CFn::Landing, args: vec![] });
                let then = BlockId(labels[pad.0 as usize]);
                let els = BlockId(f.blocks.len() as u32);
                let end = out.len() as u32;
                f.blocks[at] = Block { start: block.start, end, term: Term::Branch { cond, then, els }, loop_depth: block.loop_depth };
                at = f.blocks.len();
                f.blocks.push(block.clone());
                block.start = end;
                start = j + 1;
                other = false;
            }
        }
        term(&mut block.term, |v| read(v, out, start, &saved, &map));
        block.end = out.len() as u32;
        f.blocks[at] = block;
    }
    assert!(sites.next().is_none());
    debug_assert_eq!(f.landings(), Ok(()));
}
