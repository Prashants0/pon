//! The interpreters' memory finds misuse, and decimals follow Rust.
use tovi_ir::*;
use tovi_ssa::interp::{Stop, cast};
use tovi_ssa::ir::Interp;

fn run(insts: Vec<Inst>, slots: Vec<Slot>) -> (Result<u64, Stop>, String) {
    let end = insts.len() as u32;
    let f = IrFn {
        sym: SymId(0), locals: vec![], param_count: 0, ret: Ty::Unit, insts, slots, promises: vec![], mixes: false, strs: vec!["héy".into()], tables: vec![],
        blocks: vec![Block { start: 0, end, term: Term::Return(None), loop_depth: 0 }],
    };
    let fns = [f];
    let mut i = Interp::new(&fns, true, 1000);
    (i.call(SymId(0), &[]), i.state.stdout)
}
fn int(bits: u64) -> Inst { Inst::Const { ty: Ty::Usize, bits } }

#[test]
fn memory() {
    let slot = vec![Slot { size: 16, align: 8 }];
    let store = |off| Inst::Store { ty: Ty::Usize, addr: Value(0), off, a: Value(1) };
    let load = |off| Inst::Load { ty: Ty::Usize, addr: Value(0), off };
    let start = || vec![Inst::SlotAddr(SlotId(0)), int(7)];
    let with = |more: Vec<Inst>| run([start(), more].concat(), slot.clone());
    assert_eq!(with(vec![store(8), load(8), Inst::PrintVal { ty: Ty::Usize, a: Value(3) }]), (Ok(0), "7".into()));
    for (bad, why) in [(vec![load(0)], "never written"), (vec![store(16)], "offset 16"), (vec![store(4)], "misaligned"), (vec![store(-8)], "")] {
        assert!(matches!(with(bad.clone()).0, Err(Stop::Broken(m)) if m.contains(why)), "{bad:?}");
    }
    let free = |a| Inst::CallC { f: CFn::Free, args: vec![Value(a)] };
    let heap = vec![int(8), Inst::CallC { f: CFn::Malloc, args: vec![Value(0)] }, Inst::Store { ty: Ty::Usize, addr: Value(1), off: 0, a: Value(0) }, free(1)];
    assert_eq!(run(heap.clone(), vec![]).0, Ok(0));
    assert!(matches!(run([heap, vec![free(1)]].concat(), vec![]).0, Err(Stop::Broken(_))));
    assert_eq!(run(vec![Inst::StrAddr(0), int(4), Inst::PrintBytes { addr: Value(0), len: Value(1) }], vec![]).1, "héy");
    let bounds = Inst::Bounds { index: Value(1), len: Value(0), pos: Pos::default() };
    assert!(matches!(run(vec![int(3), int(5), bounds], vec![]).0, Err(Stop::Panic(m, _)) if m == "index out of bounds: the len is 3 but the index is 5"));
}

#[test]
fn casts_saturate() {
    for x in [f64::NAN, f64::INFINITY, -f64::INFINITY, 1e300, -1e300, 255.9, 256.0, -0.9, -1.0, 9.3e18, 1.9e19] {
        let c = |to| cast(Ty::F64, to, x.to_bits());
        assert_eq!((c(Ty::U8), c(Ty::I8), c(Ty::I64), c(Ty::U64)), (x as u8 as u64, x as i8 as u8 as u64, x as i64 as u64, x as u64));
    }
    for x in [u64::MAX, 1 << 63, (1 << 53) + 1] {
        assert_eq!(cast(Ty::U64, Ty::F64, x), (x as f64).to_bits());
        assert_eq!(cast(Ty::I64, Ty::F64, x), (x as i64 as f64).to_bits());
    }
}

#[test]
fn fill_copies_unwritten_lanes() {
    use tovi_ssa::{Block, Func, Node, Op, Packet, Term, Value};
    let f = Func {
        sym: SymId(0), ret: Ty::Unit, slots: vec![Slot { size: 16, align: 4 }],
        promises: vec![], mixes: false, strs: vec![], tables: vec![], pool: vec![],
        nodes: vec![
            Node { ty: Ty::Usize, op: Op::SlotAddr(SlotId(0)) },
            Node { ty: Ty::U32, op: Op::Load { addr: Value(0), off: 0 } },
            Node { ty: Ty::Unit, op: Op::Packet { kind: Packet::Fill, lane: Ty::U32, a: Value(0), b: Some(Value(1)) } },
        ],
        blocks: vec![Block { params: vec![], nodes: vec![Value(0), Value(1), Value(2)], term: Term::Return(None), loop_depth: 0 }],
    };
    tovi_ssa::verify::verify(&f).unwrap();
    let funcs = [(f.sym, f)].into_iter().collect();
    assert_eq!(tovi_ssa::interp::Interp::new(&funcs, 100).call(SymId(0), &[]), Ok(0));
}

/// `false & x` is false and `true | x` is true, whatever `x` is, and a number next to an unset one in a vector stays what it is.
/// But a Bool that is unset may be any byte, so `true | x` holds without being the number 1.
#[test]
fn what_an_unset_number_cannot_change() {
    use tovi_ssa::{Block, BlockId, Edge, Func, Node, Op, Term, Value};
    let node = |op, ty| Node { ty, op };
    let loc = tovi_ssa::Loc { func: SymId(0), pos: Pos::default() };
    let bin = |op, a, b| Op::Bin { op, a: Value(a), b: Value(b), trap: false, loc };
    let run = |ret: Ty, more: Vec<Node>, blocks: Vec<Block>, args: &[u64]| {
        let nodes = vec![node(Op::Param, Ty::Bool), node(Op::SlotAddr(SlotId(0)), Ty::Usize), node(Op::SlotAddr(SlotId(1)), Ty::Usize)];
        let slot = Slot { size: 16, align: 16 };
        let f = Func { sym: SymId(0), ret, slots: vec![slot, slot], promises: vec![], mixes: false, strs: vec![], tables: vec![], pool: vec![], nodes: [nodes, more].concat(), blocks };
        tovi_ssa::verify::verify(&f).unwrap();
        let funcs = [(f.sym, f)].into_iter().collect();
        tovi_ssa::interp::Interp::new(&funcs, 100).call(SymId(0), args)
    };
    let block = |params: Vec<Value>, nodes: std::ops::Range<u32>, term| Block { params, nodes: nodes.map(Value).collect(), term, loop_depth: 0 };
    let ret = |v| Term::Return(Some(Value(v)));
    // 3: any byte, 4: any number, 5: 0 or 1, 6 to 9: what is asked, 10 and 11: the answers.
    // `how`: the last one decides a branch, a select, or is itself the result, as a Bool or as a number.
    let ask = |what: &[Op], given: u64, how: usize| {
        let mut l = vec![node(Op::Load { addr: Value(1), off: 0 }, Ty::Bool), node(Op::Load { addr: Value(1), off: 0 }, Ty::I64), node(Op::Cmp { op: CmpOp::Gt, a: Value(4), b: Value(4) }, Ty::Bool)];
        l.extend(what.iter().map(|&op| node(op, Ty::Bool)));
        let last = Value(l.len() as u32 + 2);
        let (n, first) = (last.0 + 1, vec![Value(0)]);
        l.extend([node(Op::Const(1), Ty::U64), node(Op::Const(0), Ty::U64)]);
        let edge = |to| Edge { to: BlockId(to), args: vec![] };
        match how {
            0 => run(Ty::U64, l, vec![block(first, 1..n + 2, Term::Branch { cond: last, then: edge(1), els: edge(2) }), block(vec![], 0..0, ret(n)), block(vec![], 0..0, ret(n + 1))], &[given]),
            1 => { l.push(node(Op::Select { cond: last, a: Value(n), b: Value(n + 1) }, Ty::U64)); run(Ty::U64, l, vec![block(first, 1..n + 3, ret(n + 2))], &[given]) }
            2 => run(Ty::Bool, l, vec![block(first, 1..n + 2, ret(last.0))], &[given]),
            _ => { l.push(node(Op::Cast(last), Ty::U64)); run(Ty::U64, l, vec![block(first, 1..n + 3, ret(n + 2))], &[given]) }
        }
    };
    let (and, or) = (BinOp::And, BinOp::Or);
    let not = |v| Op::Not(Value(v));
    // What is asked, the parameter, the answer as a condition and as a number. None: it depends on the unset one.
    let cases: Vec<(Vec<Op>, u64, Option<u64>, Option<u64>)> = vec![
        (vec![bin(and, 0, 3)], 0, Some(0), Some(0)), (vec![bin(and, 3, 0)], 0, Some(0), Some(0)), (vec![bin(and, 0, 5)], 0, Some(0), Some(0)),
        (vec![bin(and, 0, 3)], 1, None, None), (vec![bin(and, 5, 0)], 1, None, None), (vec![bin(and, 3, 5)], 0, None, None),
        (vec![bin(or, 0, 5)], 1, Some(1), Some(1)), (vec![bin(or, 5, 0)], 1, Some(1), Some(1)),
        (vec![bin(or, 0, 3)], 1, Some(1), None), (vec![bin(or, 3, 0)], 1, Some(1), None),
        (vec![bin(or, 0, 3)], 0, None, None), (vec![bin(or, 0, 5)], 0, None, None), (vec![bin(or, 3, 5)], 1, None, None),
        // What is made of `true | x`: only its lowest bit is known.
        (vec![bin(or, 0, 3), bin(and, 6, 0)], 1, Some(1), Some(1)), (vec![bin(or, 0, 3), bin(and, 6, 6)], 1, Some(1), None), (vec![bin(or, 0, 3), bin(or, 3, 6)], 1, Some(1), None),
        (vec![bin(or, 0, 3), bin(and, 6, 3)], 1, None, None), (vec![bin(or, 0, 3), bin(and, 6, 5)], 1, None, None), (vec![bin(or, 0, 3), not(6)], 1, None, None),
        // An unset number that is 0 or 1 stays that, whichever of the two.
        (vec![not(5), bin(or, 6, 0)], 1, Some(1), Some(1)), (vec![bin(and, 3, 5), bin(or, 6, 0)], 1, Some(1), Some(1)), (vec![bin(BinOp::Xor, 5, 0), bin(or, 6, 0)], 1, Some(1), Some(1)),
        (vec![not(3), bin(or, 6, 0)], 1, Some(1), None), (vec![bin(BinOp::Xor, 3, 0), bin(or, 6, 0)], 1, Some(1), None),
        // Through a select, with the side that is taken.
        (vec![Op::Select { cond: Value(0), a: Value(5), b: Value(3) }, bin(or, 6, 0)], 1, Some(1), Some(1)), (vec![Op::Select { cond: Value(0), a: Value(3), b: Value(5) }, bin(or, 6, 0)], 1, Some(1), None),
        (vec![bin(or, 0, 3), Op::Select { cond: Value(6), a: Value(0), b: Value(3) }], 1, Some(1), Some(1)),
    ];
    for (what, given, holds, number) in &cases {
        for how in 0..4 {
            let r = ask(what, *given, how);
            match if how < 2 { holds } else { number } {
                Some(x) => assert_eq!(r, Ok(*x), "{what:?} with {given}, {how}"),
                None => assert!(matches!(&r, Err(Stop::Broken(m)) if m.contains("never written")), "{what:?} with {given}, {how}: {r:?}"),
            }
        }
    }

    // Of two or four numbers side by side all but one are there. They are moved together and calculated with, and then each one is looked at.
    let two = 2.5f64.to_bits();
    for (ty, lane, one) in [(Ty::F64x2, Ty::F64, 1.5f64.to_bits()), (Ty::F32x4, Ty::F32, 1.5f32.to_bits() as u64), (Ty::F32x2, Ty::F32, 1.5f32.to_bits() as u64)] {
        let (n, size) = (ty.size() / lane.size(), lane.size() as i32);
        for hole in 0..n {
            for at in 0..n {
                // `goes`: the vector goes on to another block before it is written.
                for (op, goes) in [None, Some(BinOp::Add), Some(BinOp::Mul)].into_iter().flat_map(|op| [(op, false), (op, true)]) {
                    let mut l = vec![node(Op::Const(one), lane)];
                    l.extend((0..n).filter(|&i| i != hole).map(|i| node(Op::Store { addr: Value(1), off: i as i32 * size, a: Value(3) }, Ty::Unit)));
                    let v = l.len() as u32 + 3;
                    l.push(node(Op::Load { addr: Value(1), off: 0 }, ty));
                    let moved = if let Some(op) = op { l.push(node(bin(op, v, v), ty)); v + 1 } else { v };
                    let last = l.len() as u32 + 3;
                    if goes { l.push(node(Op::Param, ty)) }
                    l.push(node(Op::Store { addr: Value(2), off: 0, a: Value(if goes { last } else { moved }) }, Ty::Unit));
                    l.push(node(Op::Load { addr: Value(2), off: at as i32 * size }, lane));
                    let end = l.len() as u32 + 3;
                    let blocks = if goes {
                        vec![block(vec![Value(0)], 1..last, Term::Jump(Edge { to: BlockId(1), args: vec![Value(moved)] })), block(vec![Value(last)], last + 1..end, ret(end - 1))]
                    } else { vec![block(vec![Value(0)], 1..end, ret(end - 1))] };
                    let r = run(lane, l, blocks, &[0]);
                    let float = |x: u64| if lane == Ty::F64 { f64::from_bits(x) } else { f32::from_bits(x as u32) as f64 };
                    let want = match op { None => 1.5, Some(BinOp::Add) => 3.0, _ => 2.25 };
                    if at == hole { assert!(matches!(&r, Err(Stop::Broken(m)) if m.contains("never written")), "{ty:?} {op:?} {goes} {hole} {at}: {r:?}") }
                    else { assert_eq!(r.map(float), Ok(want), "{ty:?} {op:?} {goes} {hole} {at}") }
                }
            }
        }
    }
    for high in [false, true] {
        for (a, b) in [(3, 4), (4, 3)] {
            let l = vec![node(Op::Load { addr: Value(1), off: 0 }, Ty::F64), node(Op::Const(two), Ty::F64), node(Op::Join { a: Value(a), b: Value(b) }, Ty::F64x2), node(Op::Neg { a: Value(5), trap: false, loc }, Ty::F64x2), node(Op::Half { a: Value(6), high }, Ty::F64)];
            let r = run(Ty::F64, l, vec![block(vec![Value(0)], 1..8, ret(7))], &[0]);
            if (if high { b } else { a }) == 4 { assert_eq!(r, Ok((-2.5f64).to_bits())) } else { assert!(matches!(&r, Err(Stop::Broken(m)) if m.contains("never written")), "{r:?}") }
        }
    }
}

/// A result that `select` does not choose may be unset, but making it must not trap or read memory anywhere.
#[test]
fn what_is_not_chosen_still_happens() {
    use tovi_ssa::{Block, Func, Node, Op, Term, Value};
    let (given, unset) = (Value(1), Value(3));
    let run = |ty: Ty, op: Op, args: [u64; 2]| {
        let node = |op, ty| Node { ty, op };
        let f = Func {
            sym: SymId(0), ret: ty, slots: vec![Slot { size: 8, align: 8 }],
            promises: vec![], mixes: false, strs: vec![], tables: vec![], pool: vec![],
            nodes: vec![
                node(Op::Param, Ty::Bool), node(Op::Param, ty), node(Op::SlotAddr(SlotId(0)), Ty::Usize), node(Op::Load { addr: Value(2), off: 0 }, ty),
                node(op, ty), node(Op::Const(42), ty), node(Op::Select { cond: Value(0), a: Value(5), b: Value(4) }, ty),
            ],
            blocks: vec![Block { params: vec![Value(0), Value(1)], nodes: (2..7).map(Value).collect(), term: Term::Return(Some(Value(6))), loop_depth: 0 }],
        };
        tovi_ssa::verify::verify(&f).unwrap();
        let funcs = [(f.sym, f)].into_iter().collect();
        tovi_ssa::interp::Interp::new(&funcs, 100).call(SymId(0), &args)
    };
    let add = Op::Bin { op: BinOp::Add, a: unset, b: given, trap: false, loc: tovi_ssa::Loc { func: SymId(0), pos: Pos::default() } };
    assert_eq!(run(Ty::U32, add, [1, 7]), Ok(42));
    for op in [|a, b| Op::DivUnchecked { a, b }, |a, b| Op::RemUnchecked { a, b }] {
        for (ty, by, fine) in [(Ty::U32, 2, true), (Ty::U32, 0, false), (Ty::U32, u32::MAX as u64, true), (Ty::I32, 2, true), (Ty::I32, 0, false), (Ty::I32, u32::MAX as u64, false), (Ty::I64, u64::MAX, false), (Ty::U64, u64::MAX, true)] {
            let r = run(ty, op(unset, given), [1, by]);
            if fine { assert_eq!(r, Ok(42), "{ty:?} by {by}") } else { assert!(matches!(r, Err(Stop::Broken(_))), "{ty:?} by {by}: {r:?}") }
            assert!(matches!(run(ty, op(unset, given), [0, by]), Err(Stop::Broken(_))), "{ty:?} by {by}, chosen");
            assert!(matches!(run(ty, op(given, unset), [1, by]), Err(Stop::Broken(_))), "{ty:?} by an unset number");
        }
    }
}

/// Every operation that divides, reads, writes or calls: an unset operand that decides whether that goes well is reported,
/// and an unset number does not hide an address where nothing is, or where only a part is.
#[test]
fn unset_operands_hide_nothing() {
    use tovi_ssa::{Args, Block, Expr, Func, Lane, Node, Op, Packet, Term, Value};
    use Lane::*;
    // 40 bytes to read, a slot of 40 bytes to write to, an unset number, one that is set, an address where nothing is,
    // the last 8 bytes to read and to write, and an address between two numbers.
    const READ: Value = Value(1); const WRITE: Value = Value(2); const UNSET: Value = Value(3); const SET: Value = Value(4); const NOWHERE: Value = Value(5);
    const READ_END: Value = Value(6); const WRITE_END: Value = Value(7); const ASKEW: Value = Value(8); const DECIMALS: Value = Value(9); const ORDER: Value = Value(15);
    let run = |ty: Ty, op: Op, pool: &[Value], chosen: u64| {
        let node = |op, ty| Node { ty, op };
        let loc = tovi_ssa::Loc { func: SymId(0), pos: Pos::default() };
        let add = |a, n| Op::Bin { op: BinOp::Add, a, b: Value(n), trap: false, loc };
        let mut nodes = vec![
            node(Op::Param, Ty::Bool), node(Op::TableAddr(0), Ty::Usize), node(Op::SlotAddr(SlotId(0)), Ty::Usize), node(Op::Load { addr: Value(10), off: 0 }, Ty::Usize),
            node(Op::Const(1), Ty::Usize), node(Op::Const(2), Ty::Usize), node(add(READ, 11), Ty::Usize), node(add(WRITE, 11), Ty::Usize), node(add(READ, 12), Ty::Usize),
            node(Op::Join { a: Value(13), b: Value(14) }, Ty::F64x2),
            node(Op::SlotAddr(SlotId(1)), Ty::Usize), node(Op::Const(32), Ty::Usize), node(Op::Const(4), Ty::Usize), node(Op::Const(0), Ty::F64), node(Op::Load { addr: Value(10), off: 0 }, Ty::F64), node(Op::Const(0), Ty::U8),
            node(op, ty),
        ];
        let mut order: Vec<Value> = [1, 2, 10, 3, 4, 5, 11, 12, 6, 7, 8, 13, 14, 9, 15, 16].map(Value).to_vec();
        let (mut last, mut ret) = (Value(16), ty);
        // Without a result only the effect counts.
        if ty == Ty::Unit { ret = Ty::Usize; nodes.push(node(Op::Const(0), ret)); last = Value(17); order.push(last) }
        if ty.is_vector() { ret = Ty::F64; nodes.push(node(Op::Half { a: last, high: true }, ret)); last = Value(17); order.push(last) }
        let n = nodes.len() as u32;
        nodes.push(node(Op::Const(42), ret));
        nodes.push(node(Op::Select { cond: Value(0), a: Value(n), b: last }, ret));
        order.extend([Value(n), Value(n + 1)]);
        let table = Table { bytes: [1u64, 2, 3, 4, 5].iter().flat_map(|x| x.to_le_bytes()).collect(), ..Default::default() };
        let f = Func {
            sym: SymId(0), ret, slots: vec![Slot { size: 40, align: 16 }, Slot { size: 8, align: 8 }], promises: vec![], mixes: false, strs: vec!["one".into()],
            tables: vec![table.into()], pool: pool.to_vec(), nodes,
            blocks: vec![Block { params: vec![Value(0)], nodes: order, term: Term::Return(Some(Value(n + 1))), loop_depth: 0 }],
        };
        tovi_ssa::verify::verify(&f).unwrap_or_else(|e| panic!("{op:?}: {e:?}"));
        let g = Func {
            sym: SymId(1), ret: Ty::Usize, slots: vec![], promises: vec![], mixes: false, strs: vec![], tables: vec![], pool: vec![],
            nodes: vec![node(Op::Param, Ty::Usize)], blocks: vec![Block { params: vec![Value(0)], nodes: vec![], term: Term::Return(Some(Value(0))), loop_depth: 0 }],
        };
        let funcs = [(f.sym, f), (g.sym, g)].into_iter().collect();
        tovi_ssa::interp::Interp::new(&funcs, 100).call(SymId(0), &[chosen])
    };
    let broken = |ty: Ty, op: Op, pool: &[Value]| for chosen in [1, 0] {
        let r = run(ty, op, pool, chosen);
        assert!(matches!(r, Err(Stop::Broken(_))), "{op:?} {pool:?}, chosen {chosen}: {r:?}");
    };
    let fine = |ty: Ty, op: Op, pool: &[Value]| { let r = run(ty, op, pool, 1); assert_eq!(r, Ok(42), "{op:?} {pool:?}") };
    // Its result is fine to have as long as nobody needs it.
    let only_unset = |ty: Ty, op: Op, pool: &[Value]| {
        fine(ty, op, pool);
        let r = run(ty, op, pool, 0);
        assert!(matches!(&r, Err(Stop::Broken(m)) if m.contains("never written")), "{op:?} {pool:?}, needed: {r:?}");
    };

    // Reading and writing one number or vector.
    let load = |addr| Op::Load { addr, off: 0 };
    let store = |addr, a| Op::Store { addr, off: 0, a };
    for (ty, ends) in [(Ty::Usize, true), (Ty::F64x2, false)] {
        fine(ty, load(READ), &[]);
        for at in [UNSET, NOWHERE, ASKEW] { broken(ty, load(at), &[]) }
        if ends { fine(ty, load(READ_END), &[]); only_unset(ty, load(WRITE_END), &[]) } else { broken(ty, load(READ_END), &[]); broken(ty, load(WRITE_END), &[]) }
        only_unset(ty, load(WRITE), &[]);
    }
    for (a, ends) in [(UNSET, true), (SET, true), (DECIMALS, false)] {
        fine(Ty::Unit, store(WRITE, a), &[]);
        for at in [UNSET, NOWHERE, READ] { broken(Ty::Unit, store(at, a), &[]) }
        if ends { fine(Ty::Unit, store(WRITE_END, a), &[]) } else { broken(Ty::Unit, store(WRITE_END, a), &[]) }
    }
    // Packets.
    let packet = |kind, a, b| Op::Packet { kind, lane: Ty::Usize, a, b };
    for (kind, lane) in [(Packet::Sum, Ty::Usize), (Packet::Min, Ty::U32), (Packet::Max, Ty::U32)] {
        let op = |a| Op::Packet { kind, lane, a, b: None };
        fine(lane, op(READ), &[]);
        for at in [UNSET, NOWHERE, READ_END] { broken(lane, op(at), &[]) }
    }
    for op in [CmpOp::Eq, CmpOp::Lt] {
        let count = |a, b| packet(Packet::Count(op), a, Some(b));
        fine(Ty::Usize, count(READ, SET), &[]);
        only_unset(Ty::Usize, count(READ, UNSET), &[]);
        for at in [UNSET, NOWHERE, ASKEW, READ_END] { for b in [SET, UNSET] { broken(Ty::Usize, count(at, b), &[]) } }
    }
    for b in [SET, UNSET] {
        fine(Ty::Unit, packet(Packet::Fill, WRITE, Some(b)), &[]);
        for at in [UNSET, NOWHERE, READ, WRITE_END] { broken(Ty::Unit, packet(Packet::Fill, at, Some(b)), &[]) }
    }
    fine(Ty::Unit, packet(Packet::Copy, WRITE, Some(READ)), &[]);
    for (to, from) in [(UNSET, READ), (WRITE, UNSET), (UNSET, UNSET), (NOWHERE, READ), (WRITE, NOWHERE), (WRITE_END, READ), (WRITE, READ_END)] { broken(Ty::Unit, packet(Packet::Copy, to, Some(from)), &[]) }
    // Sums and writes of expressions over 16 and 32 bytes; from 16 bytes before the end the second packet is missing half.
    for bytes in [16, 32] {
        let vector = |code: [Lane; 3], store, a, b, c| Op::Vector { bytes, e: Expr([code[0], code[1], code[2], End, End, End, End]), store, lane: Ty::Usize, a, b, c };
        for (code, number) in [([A, ScalarB, Add], true), ([Next, ScalarB, Add], true), ([A, B, Add], false)] {
            let sum = |a, b| vector(code, false, a, b, a);
            fine(Ty::Usize, sum(READ, if number { SET } else { READ }), &[]);
            if number { only_unset(Ty::Usize, sum(READ, UNSET), &[]) } else { broken(Ty::Usize, sum(READ, UNSET), &[]) }
            for at in [UNSET, NOWHERE, ASKEW, READ_END] { for b in [SET, UNSET] { broken(Ty::Usize, sum(at, b), &[]) } }
        }
        let skip = |b| vector([Skip, ScalarB, Add], false, READ, b, READ);
        if bytes == 16 { only_unset(Ty::Usize, skip(UNSET), &[]) } else { broken(Ty::Usize, skip(UNSET), &[]); broken(Ty::Usize, skip(SET), &[]) }
        for last in [ScalarC, Index] {
            only_unset(Ty::Usize, vector([A, last, Add], false, READ, READ, UNSET), &[]);
            for at in [UNSET, NOWHERE, READ_END] { broken(Ty::Usize, vector([A, last, Add], false, at, at, UNSET), &[]) }
        }
        broken(Ty::Usize, vector([A, C, Add], false, READ, READ, UNSET), &[]);
        let write = |to, from| vector([B, B, Add], true, to, from, to);
        fine(Ty::Unit, write(WRITE, READ), &[]);
        for (to, from) in [(UNSET, READ), (WRITE, UNSET), (NOWHERE, READ), (WRITE, NOWHERE), (WRITE_END, READ), (WRITE, READ_END), (READ, READ)] { broken(Ty::Unit, write(to, from), &[]) }
        broken(Ty::Unit, vector([B, ScalarC, Add], true, WRITE, READ, UNSET), &[]);
    }
    // Everything else that acts needs all of its operands.
    let all = Args { start: 0, len: 1 };
    let two = Args { start: 0, len: 2 };
    let copy = |to, from| Op::Copy { to, from, size: 24, align: 8 };
    fine(Ty::Unit, copy(WRITE, READ), &[]);
    for (to, from) in [(UNSET, READ), (WRITE, UNSET), (NOWHERE, READ), (WRITE, NOWHERE), (WRITE_END, READ), (WRITE, READ_END)] { broken(Ty::Unit, copy(to, from), &[]) }
    let loc = tovi_ssa::Loc { func: SymId(0), pos: Pos::default() };
    let call = Op::Call { callee: SymId(1), args: all, caller: loc };
    fine(Ty::Usize, call, &[SET]);
    broken(Ty::Usize, call, &[UNSET]);
    broken(Ty::Usize, Op::CallAt { args: two }, &[SET, UNSET]);
    broken(Ty::Usize, Op::CallC { f: CFn::Malloc, args: all }, &[UNSET]);
    for (a, b) in [(SET, UNSET), (UNSET, SET)] { broken(Ty::Unit, Op::Bounds { index: a, len: b, loc }, &[]) }
    for (addr, len) in [(READ, UNSET), (UNSET, SET), (NOWHERE, SET)] {
        broken(Ty::Unit, Op::PrintBytes { addr, len }, &[]);
        broken(Ty::Unit, Op::PanicBytes { addr, len, loc }, &[]);
    }
    broken(Ty::Unit, Op::PrintVal(UNSET), &[]);
    for (a, buf) in [(UNSET, WRITE), (SET, UNSET), (SET, NOWHERE)] { broken(Ty::Usize, Op::Format { a, debug: false, buf }, &[]) }
    // One operand that decides is unset and all the others are right: that is the reason that is given, not what an unset address happens to be.
    let vector = |code: [Lane; 3], store, a, b, c| Op::Vector { bytes: 16, e: Expr([code[0], code[1], code[2], End, End, End, End]), store, lane: Ty::Usize, a, b, c };
    let atomic = |op, len| Op::Atomic { op, ty: Ty::Usize, args: Args { start: 0, len } };
    for (ty, op, pool) in [
        (Ty::Usize, load(UNSET), vec![]), (Ty::F64x2, load(UNSET), vec![]), (Ty::Unit, store(UNSET, SET), vec![]), (Ty::Unit, store(UNSET, DECIMALS), vec![]),
        (Ty::Usize, packet(Packet::Sum, UNSET, None), vec![]), (Ty::Usize, packet(Packet::Count(CmpOp::Eq), UNSET, Some(SET)), vec![]), (Ty::Unit, packet(Packet::Fill, UNSET, Some(SET)), vec![]),
        (Ty::Unit, packet(Packet::Copy, UNSET, Some(READ)), vec![]), (Ty::Unit, packet(Packet::Copy, WRITE, Some(UNSET)), vec![]),
        (Ty::Usize, vector([A, B, Add], false, UNSET, READ, READ), vec![]), (Ty::Usize, vector([A, B, Add], false, READ, UNSET, READ), vec![]), (Ty::Usize, vector([A, C, Add], false, READ, READ, UNSET), vec![]),
        (Ty::Unit, vector([B, C, Add], true, UNSET, READ, READ), vec![]), (Ty::Unit, vector([B, C, Add], true, WRITE, UNSET, READ), vec![]), (Ty::Unit, vector([B, C, Add], true, WRITE, READ, UNSET), vec![]),
        (Ty::Unit, copy(UNSET, READ), vec![]), (Ty::Unit, copy(WRITE, UNSET), vec![]),
        (Ty::Usize, Op::DivUnchecked { a: SET, b: UNSET }, vec![]), (Ty::Usize, Op::RemUnchecked { a: SET, b: UNSET }, vec![]), (Ty::Usize, Op::Bin { op: BinOp::Div, a: SET, b: UNSET, trap: false, loc }, vec![]),
        (Ty::Usize, call, vec![UNSET]), (Ty::Usize, Op::CallAt { args: two }, vec![SET, UNSET]), (Ty::Usize, Op::CallC { f: CFn::Malloc, args: all }, vec![UNSET]),
        (Ty::Unit, Op::Bounds { index: UNSET, len: SET, loc }, vec![]), (Ty::Unit, Op::Bounds { index: SET, len: UNSET, loc }, vec![]),
        (Ty::Unit, Op::PrintBytes { addr: UNSET, len: SET }, vec![]), (Ty::Unit, Op::PrintBytes { addr: READ, len: UNSET }, vec![]), (Ty::Usize, Op::Format { a: SET, debug: false, buf: UNSET }, vec![]),
        (Ty::Unit, Op::PanicBytes { addr: UNSET, len: SET, loc }, vec![]), (Ty::Unit, Op::PanicBytes { addr: READ, len: UNSET, loc }, vec![]), (Ty::Unit, Op::PrintVal(UNSET), vec![]),
        (Ty::Usize, Op::FormatFixed { a: Value(14), digits: 2, buf: WRITE }, vec![]), (Ty::Usize, Op::FormatFixed { a: Value(13), digits: 2, buf: UNSET }, vec![]), (Ty::Unit, Op::PrintFixed { a: Value(14), digits: 2 }, vec![]),
        (Ty::Usize, atomic(AtomicOp::Load, 2), vec![UNSET, ORDER]), (Ty::Usize, atomic(AtomicOp::Add, 3), vec![UNSET, SET, ORDER]), (Ty::Usize, atomic(AtomicOp::Add, 3), vec![WRITE, UNSET, ORDER]),
        (Ty::Usize, atomic(AtomicOp::CompareExchange, 5), vec![WRITE, UNSET, SET, ORDER, ORDER]), (Ty::Usize, atomic(AtomicOp::CompareExchange, 5), vec![WRITE, SET, UNSET, ORDER, ORDER]),
        (Ty::Unit, atomic(AtomicOp::Store, 3), vec![UNSET, SET, ORDER]), (Ty::Unit, atomic(AtomicOp::Store, 3), vec![WRITE, UNSET, ORDER]),
    ] {
        for chosen in [1, 0] {
            let r = run(ty, op, &pool, chosen);
            assert!(matches!(&r, Err(Stop::Broken(m)) if m.contains("uses Value(3), which was") || m.contains("uses Value(14), which was")), "{op:?} {pool:?}, chosen {chosen}: {r:?}");
        }
    }
}
