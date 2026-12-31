//! Code for both processors of functions with operations on several numbers at once. The allocation is checked for both.
use tovi_ir::*;
use tovi_opt::{Options, Use, optimize_in_program_for, pass};

fn front(src: &str) -> Vec<IrFn> {
    let items = tovi_front::scan(src).unwrap_or_else(|d| panic!("{d:?}\n{src}"));
    let mut sigs = tovi_front::Sigs::new();
    for i in &items { let s = sigs.intern(&i.name); sigs.set(s, Some(i.sig.clone())) }
    let mut funcs = items.iter().filter(|i| i.is_fn()).map(|i| match tovi_front::lower_fn(&src[i.start as usize..i.end as usize], i, &sigs) { Ok(l) => l.ir, Err(d) => panic!("{d:?}\n{src}") }).collect();
    tovi_front::complete(&mut funcs, &sigs);
    funcs
}

/// More vectors at once than there are registers, and some in every place where one can be on the stack.
#[test]
fn more_than_fit() {
    for ty in ["f64", "f32"] {
        for n in [4usize, 12, 40, 70] {
            let mut body = String::new();
            for i in 0..n { body += &format!("let v{i} = a[{i}] * b[{}] + t; ", (i + n / 4 * 2) % n) }
            for i in 0..n { body += &format!("a[{i}] = -(v{i} / v{}) - v{}.sqrt(); ", (i + n / 4 * 2) % n, (i + 2) % n) }
            for k in [1, 3] { body += &format!("a[0] += v{k}; ") }
            // What is only read is loaded number by number.
            body += "b[0] = t;";
            let src = format!("fn f(a: &mut [{ty}; {n}], b: &mut [{ty}; {n}], t: {ty}) {{ {body} }}");
            let f = &front(&src)[0];
            for platform in [Platform::MacArm64, Platform::LinuxArm64, Platform::LinuxX64, Platform::MacX64, Platform::WinX64, Platform::WinArm64] {
                let f = optimize_in_program_for(f, &|_| None, &|_| Use::default(), Options { overflow_checks: false, passes: !pass::SOON }, platform).func;
                let vectors = f.nodes.iter().filter(|n| n.ty.is_vector()).count();
                assert!(vectors >= n, "{vectors} vectors\n{}", tovi_opt::print(&f));
                for force in 0..3 { if let Err(e) = tovi_emit::emit_limited_for(&f, platform, force) { panic!("{platform:?} {force}: {}\n{}", e.chars().take(3000).collect::<String>(), tovi_opt::print(&f)) } }
            }
        }
    }
}

/// Behind a loop, a vector may still be in use when something is called. Of the registers that a call keeps on ARM64, it keeps 8 bytes.
#[test]
fn in_use_across_a_call() {
    let turn = "x += a[i]; y += a[i + 1]; i += 1;";
    for (ty, behind) in [("f64", "x + y"), ("f32", "x + y"), ("f32", "(x + y) * (z + w)"), ("f64", "x * 2.0 - y")] {
        let turn = format!("{turn} {}", if behind.contains('w') { "z += a[i + 1]; w += a[i + 2];" } else { "" });
        for rest in [
            format!("loop {{ {turn} if i >= n {{ break; }} }} t = g(t); {behind} + t"),
            // Only on one of the ways out
            format!("loop {{ {turn} if i >= n {{ break; }} if a[i] > t {{ t = g(t); break; }} }} {behind} + t"),
            // Two ways out, right into the next loop
            format!("loop {{ {turn} if i >= n {{ t = 1.0; break; }} r = r * 0.5 + a[i]; if r > t {{ t = r; break; }} }} let mut j = 0; loop {{ t = g(t) * x - y; j += 1; if j >= n {{ break; }} }} {behind} + t"),
        ] {
            let src = format!("fn g(x: {ty}) -> {ty} {{ x }}\nfn f(a: &mut [{ty}; 40], n: usize, s: {ty}) -> {ty} {{
                let mut x = 0.0; let mut y = 0.0; let mut z = 0.0; let mut w = 0.0; let mut r = 1.0; let mut t = s; let mut i = 0; {rest} }}");
            let f = &front(&src)[1];
            for platform in [Platform::MacArm64, Platform::LinuxArm64, Platform::LinuxX64, Platform::MacX64, Platform::WinX64, Platform::WinArm64] {
                let f = optimize_in_program_for(f, &|_| None, &|_| Use::default(), Options { overflow_checks: false, passes: !pass::SOON }, platform).func;
                assert!(f.nodes.iter().any(|n| n.ty.is_vector()), "{}", tovi_opt::print(&f));
                for force in 0..3 { if let Err(e) = tovi_emit::emit_limited_for(&f, platform, force) { panic!("{platform:?} {force}: {}\n{}", e.chars().take(3000).collect::<String>(), tovi_opt::print(&f)) } }
            }
        }
    }
}

/// A loop hands its `n` vectors round by `by` places, more than there are registers for. What it is given ends up in memory again.
fn round(ty: Ty, n: u32, by: u32) -> tovi_ssa::Func {
    use tovi_ssa::{Block, Edge, Func, Node, Op, Term, Value};
    let mut nodes = vec![];
    let mut node = |op, ty| { nodes.push(Node { op, ty }); Value(nodes.len() as u32 - 1) };
    let mut blocks = vec![];
    let mut block = |params: Vec<Value>, nodes: Vec<Value>, term, loop_depth| blocks.push(Block { params, nodes, term, loop_depth });
    let (at, turns) = (node(Op::Param, Ty::Usize), node(Op::Param, Ty::Usize));
    let zero = node(Op::Const(0), Ty::Usize);
    let given: Vec<Value> = (0..n).map(|i| node(Op::Load { addr: at, off: i as i32 * 16 }, ty)).collect();
    let i = node(Op::Param, Ty::Usize);
    let held: Vec<Value> = (0..n).map(|_| node(Op::Param, ty)).collect();
    let one = node(Op::Const(1), Ty::Usize);
    let loc = tovi_ssa::Loc { func: SymId(0), pos: Default::default() };
    let next = node(Op::Bin { op: BinOp::Add, a: i, b: one, trap: false, loc }, Ty::Usize);
    let more = node(Op::Cmp { op: CmpOp::Lt, a: next, b: turns }, Ty::Bool);
    let stores = (0..n).map(|i| node(Op::Store { addr: at, off: i as i32 * 16, a: held[i as usize] }, Ty::Unit)).collect();
    let turned = (0..n).map(|i| held[((i + by) % n) as usize]);
    block(vec![at, turns], [zero].into_iter().chain(given.iter().copied()).collect(), Term::Jump(Edge { to: BlockId(1), args: [zero].into_iter().chain(given).collect() }), 0);
    let then = Edge { to: BlockId(1), args: [next].into_iter().chain(turned).collect() };
    block([i].into_iter().chain(held.iter().copied()).collect(), vec![one, next, more], Term::Branch { cond: more, then, els: Edge { to: BlockId(2), args: vec![] } }, 1);
    block(vec![], stores, Term::Return(None), 0);
    Func { sym: SymId(0), ret: Ty::Unit, nodes, pool: vec![], blocks, slots: vec![], promises: vec![], mixes: false, strs: vec![], tables: vec![] }
}

/// Vectors in registers and on the stack change places: what is kept aside meanwhile has to be a whole vector.
#[test]
fn round_in_a_circle() {
    for (ty, n) in [(Ty::F64x2, 20), (Ty::F64x2, 34), (Ty::F32x4, 48)] {
        for by in [1, 3, n / 2, n - 1] {
            let f = round(ty, n, by);
            for platform in [Platform::MacArm64, Platform::LinuxArm64, Platform::LinuxX64, Platform::MacX64, Platform::WinX64, Platform::WinArm64] {
                for force in 0..3 { if let Err(e) = tovi_emit::emit_limited_for(&f, platform, force) { panic!("{platform:?} {force}: {n} by {by}: {e}") } }
            }
        }
    }
}
