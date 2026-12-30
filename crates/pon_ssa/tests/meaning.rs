//! The interpreters' memory finds misuse, and decimals follow Rust.
use pon_ir::*;
use pon_ssa::interp::{Stop, cast};
use pon_ssa::ir::Interp;

fn run(insts: Vec<Inst>, slots: Vec<Slot>) -> (Result<u64, Stop>, String) {
    let end = insts.len() as u32;
    let f = IrFn {
        raw_access: false, sym: SymId(0), locals: vec![], param_count: 0, ret: Ty::Unit, insts, slots, promises: vec![], mixes: false, strs: vec!["héy".into()], tables: vec![],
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
    use pon_ssa::{Block, Func, Node, Op, Packet, Term, Value};
    let f = Func {
        raw_access: false, sym: SymId(0), ret: Ty::Unit, slots: vec![Slot { size: 16, align: 4 }],
        promises: vec![], mixes: false, strs: vec![], tables: vec![], pool: vec![],
        nodes: vec![
            Node { ty: Ty::Usize, op: Op::SlotAddr(SlotId(0)) },
            Node { ty: Ty::U32, op: Op::Load { addr: Value(0), off: 0 } },
            Node { ty: Ty::Unit, op: Op::Packet { kind: Packet::Fill, lane: Ty::U32, a: Value(0), b: Some(Value(1)) } },
        ],
        blocks: vec![Block { params: vec![], nodes: vec![Value(0), Value(1), Value(2)], term: Term::Return(None), loop_depth: 0 }],
    };
    pon_ssa::verify::verify(&f).unwrap();
    let funcs = [(f.sym, f)].into_iter().collect();
    assert_eq!(pon_ssa::interp::Interp::new(&funcs, 100).call(SymId(0), &[]), Ok(0));
}

#[test]
fn lane_expression_types_and_stack() {
    use pon_ssa::{Expr, Lane::*};
    let valid = |code, lane, store| Expr(code).valid(lane, store, Some(Ty::Usize), Some(Ty::Usize));
    assert!(valid([A, Skip, Add, Next, ScalarB, Add, Xor], Ty::Usize, false));
    assert!(!valid([A, Skip, Add, Next, ScalarB, Add, Xor], Ty::Usize, true));
    assert!(!valid([A, Add, End, End, End, End, End], Ty::U32, false));
    assert!(!valid([A, B, End, End, End, End, End], Ty::U32, true));
    assert!(!valid([A, B, Add, End, End, End, End], Ty::F64, false));
    assert!(!valid([A, B, Div, End, End, End, End], Ty::I32, true));
    assert!(!valid([A, B, Mul, End, End, End, End], Ty::I64, true));
}
