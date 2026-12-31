use tovi_ssa::{Edge, Func, Loc, Op, Term, Value};
use std::fmt::Write;

/// Readable text for a function. Constants are shown where they are used.
pub fn print(f: &Func) -> String {
    let val = |v: Value| match f.node(v).op {
        Op::Const(c) => tovi_ssa::mem::text(f.ty(v), c),
        _ => format!("v{}", v.0),
    };
    let list = |vs: &[Value]| vs.iter().map(|&v| val(v)).collect::<Vec<_>>().join(", ");
    let edge = |e: &Edge| if e.args.is_empty() { format!("b{}", e.to.0) } else { format!("b{}({})", e.to.0, list(&e.args)) };
    let at = |l: Loc| format!("  @f{}:{}:{}", l.func.0, l.pos.line, l.pos.col);
    let mut s = String::new();
    for (i, b) in f.blocks.iter().enumerate() {
        let params: Vec<String> = b.params.iter().map(|&p| format!("v{}: {:?}", p.0, f.ty(p))).collect();
        let _ = writeln!(s, "b{i}({}):{}", params.join(", "), if b.loop_depth > 0 { format!("  // loop {}", b.loop_depth) } else { String::new() });
        for &v in &b.nodes {
            let n = f.node(v);
            let checked = |t: bool| if t { " checked" } else { "" };
            let what = match n.op {
                Op::Const(_) => continue,
                Op::Param => "param?".into(),
                Op::Bin { op, a, b, trap, loc } => format!("{op:?}{} {}, {}{}", checked(trap), val(a), val(b), if trap { at(loc) } else { String::new() }),
                Op::Cmp { op, a, b } => format!("{op:?} {}, {}", val(a), val(b)),
                Op::Not(a) => format!("Not {}", val(a)),
                Op::Neg { a, trap, loc } => format!("Neg{} {}{}", checked(trap), val(a), if trap { at(loc) } else { String::new() }),
                Op::Cast(a) => format!("Cast {:?} {}", f.ty(a), val(a)),
                Op::Bits(a) => format!("Bits {:?} {}", f.ty(a), val(a)),
                Op::Select { cond, a, b } => format!("Select {}, {}, {}", val(cond), val(a), val(b)),
                Op::MulHi { a, b } => format!("MulHi {}, {}", val(a), val(b)),
                Op::Fma { a, b, c } => format!("Fma {}, {}, {}", val(a), val(b), val(c)),
                Op::Bit { op, a } => format!("{op:?} {}", val(a)),
                Op::Rotate { left, a, b } => format!("{} {}, {}", if left { "RotateLeft" } else { "RotateRight" }, val(a), val(b)),
                Op::DivUnchecked { a, b } => format!("DivUnchecked {}, {}", val(a), val(b)),
                Op::RemUnchecked { a, b } => format!("RemUnchecked {}, {}", val(a), val(b)),
                Op::CallAt { args } => format!("CallAt({})", list(f.args(args))),
                Op::Call { callee, args, .. } => format!("Call f{}({})", callee.0, list(f.args(args))),
                Op::Load { addr, off } => format!("Load {} + {off}", val(addr)),
                Op::Store { addr, off, a } => format!("Store {:?} {} + {off}, {}", f.ty(a), val(addr), val(a)),
                Op::Copy { to, from, size, .. } => format!("Copy {}, {}, {size}", val(to), val(from)),
                Op::Bounds { index, len, loc } => format!("Bounds {}, {}{}", val(index), val(len), at(loc)),
                Op::PrintStr(n) => format!("PrintStr {:?}", f.strs[n as usize]),
                Op::PrintVal(a) => format!("PrintVal {}", val(a)),
                ref op => { let mut l = vec![]; op.operands(&f.pool, |v| l.push(v)); format!("{op:?} [{}]", list(&l)) }
            };
            let _ = if n.ty == tovi_ir::Ty::Unit { writeln!(s, "    {what}") } else { writeln!(s, "    v{}: {:?} = {what}", v.0, n.ty) };
        }
        let _ = match &b.term {
            Term::Jump(e) => writeln!(s, "    jump {}", edge(e)),
            Term::Branch { cond, then, els } => writeln!(s, "    branch {}, {}, {}", val(*cond), edge(then), edge(els)),
            Term::Return(None) => writeln!(s, "    return"),
            Term::Return(Some(v)) => writeln!(s, "    return {}", val(*v)),
            Term::Panic { msg, loc } => writeln!(s, "    panic {:?}{}", f.strs[*msg as usize], at(*loc)),
            Term::Unreachable => writeln!(s, "    unreachable"),
        };
    }
    s
}
