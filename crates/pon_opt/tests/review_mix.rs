//! Review: which types `promote` tells of when it puts smaller ones into a cell of a Usize.
mod common;
use common::build::Fun;
use common::*;
use pon_ir::*;
use pon_opt::{Options, pass};
#[test]
fn a_bool_beside_a_byte_and_a_length() {
    let mut bad = vec![];
    for (order, turn) in (0..24).map(|n| (n % 6, n / 6)) { for mixes in [false, true] {
        // n, c, k: `m` stays in memory, as one of its words is found by an index.
        let mut f = Fun::new(1, &[Ty::Usize, Ty::Bool, Ty::Usize, Ty::Bool], Ty::U64);
        f.f.mixes = mixes;
        let (e, sum) = (f.slot(8, 8), f.local(Ty::U64));
        let at = f.arg(2); let b = f.arg(3); f.store(Ty::Bool, at, 0, b);
        
        let c = f.arg(1);
        // Block 1 is the first arm; the bool's is taken if `c`.
        let (yes, no) = if turn & 1 == 0 { (2, 1) } else { (1, 2) }; let (yes, no) = if turn & 2 == 0 { (yes, no) } else { (no, yes) }; f.branch(0, c, yes, no);
        // It is a bool, which is read as a byte too.
        let put = |f: &mut Fun, how: u32| match how {
            0 => { let (at, v) = (f.at(e), f.arg(3)); let v = f.i(Inst::Not { ty: Ty::Bool, a: v }); f.store(Ty::Bool, at, 0, v) }
            1 => { let at = f.at(e); let v = f.load(Ty::U8, at, 0); let at = f.at(e); f.store(Ty::U8, at, 0, v) }
            _ => { let at = f.at(e); let v = f.load(Ty::Bool, at, 0); let v = f.i(Inst::Not { ty: Ty::Bool, a: v }); let v = f.i(Inst::Not { ty: Ty::Bool, a: v }); let at = f.at(e); f.store(Ty::Bool, at, 0, v) }
        };
        for arm in [turn & 1, 1 - (turn & 1)] {
            if arm == 0 { let (at, n) = (f.at(e), f.arg(0)); f.store(Ty::Usize, at, 0, n) }
            else { put(&mut f, 0); if order & 1 == 0 { put(&mut f, 1) } if order < 4 { put(&mut f, 2) } if order == 5 { put(&mut f, 1) } }
            f.jump(0, 3);
        }
        let (to, from) = (f.arg(2), f.at(e)); f.copy(to, from, 8);
        let c = f.arg(1); if turn & 2 == 0 { f.branch(0, c, 4, 5) } else { f.branch(0, c, 5, 4) }
        let at = f.arg(2); let v = f.load(Ty::Bool, at, 0); let v = f.i(Inst::Cast { from: Ty::Bool, to: Ty::U64, a: v }); f.set(sum, v); f.jump(0, 6);
        let at = f.arg(2); let v = f.load(Ty::Usize, at, 0); let v = f.i(Inst::Cast { from: Ty::Usize, to: Ty::U64, a: v }); f.set(sum, v); f.jump(0, 6);
        let v = f.get(sum);
        let f = f.ret(Some(v));
        if std::env::var("SHOW").is_ok() && true { let r = pon_opt::optimize(&f, &|_| None, Options { overflow_checks: true, ..Options::default() }); println!("turn {turn} order {order} mixes {mixes} out {}\n{}", r.func.mixes, pon_opt::print(&r.func)) }
        let args: Vec<Vec<u64>> = (0..16).map(|n| vec![n * 77, n & 1, n >> 1 & 1, n >> 2 & 1]).collect();
        // The caller: a slot, whose address goes to the other function.
        let mut g = Fun::new(0, &[Ty::Usize, Ty::Bool, Ty::Usize, Ty::Bool], Ty::U64);
        g.f.mixes = true;
        let m = g.slot(8, 8); let (at, a, b, c) = (g.at(m), g.arg(0), g.arg(1), g.arg(3));
        let r = g.call(1, &[a, b, at, c], Ty::U64);
        let (at, one) = (g.at(m), g.u(1)); g.i(Inst::PrintBytes { addr: at, len: one });
        let g = g.ret(Some(r));
        for passes in [u32::MAX, pass::PROMOTE | pass::MEMORY | pass::SIMPLIFY] {
            let o = Options { overflow_checks: true, passes };
            let map = [&f, &g].into_iter().map(|f| (f.sym, pon_opt::optimize(f, &|_| None, o).func)).collect();
            for a in &args {
                let (want, got) = (run_ir(&[f.clone(), g.clone()], SymId(0), a, true, 20_000), run_ssa(&map, SymId(0), a, 100_000, &Default::default())); let got = (got.0, got.1);
                assert!(matches!(want.1, End::Value(_)), "{want:?}");
                if want != got { bad.push(format!("turn {turn} order {order} mixes {mixes} passes {passes:#x} {a:?}: want {want:?} got {got:?}")); break }
            }
        }
    } }
    println!("{}", bad.join("\n")); assert!(bad.is_empty(), "{} wrong", bad.len());
}
