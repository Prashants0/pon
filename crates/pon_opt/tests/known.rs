//! What functions do with the addresses they are given, for a whole program.
use pon_ir::{Block, Inst, IrFn, Local, Pos, Promise, SymId, Term, Ty, Value};
use pon_opt::{Facts, Size, facts, lent, size};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

/// A function of three addresses that stores some of them and passes others on: (function, its parameter, which one).
fn function(sym: usize, stores: &[u32], calls: &[(usize, usize, u32)]) -> IrFn {
    let mut insts: Vec<Inst> = (0..3).map(|p| Inst::Get(Local(p))).collect();
    insts.push(Inst::Const { ty: Ty::Usize, bits: 0 });
    for &p in stores { insts.push(Inst::Store { ty: Ty::Usize, addr: Value(3), off: 0, a: Value(p) }) }
    for &(callee, k, p) in calls {
        let args: Vec<Value> = (0..3).map(|i| Value(if i == k { p } else { 3 })).collect();
        insts.push(Inst::Call { callee: SymId(callee as u32), caller: Pos::default(), args: args.into(), ret: Ty::Unit });
    }
    let blocks = vec![Block { start: 0, end: insts.len() as u32, term: Term::Return(None), loop_depth: 0 }];
    IrFn { raw_access: false, sym: SymId(sym as u32), locals: vec![Ty::Usize; 3], param_count: 3, ret: Ty::Unit, insts, blocks, slots: vec![], promises: vec![], mixes: false, strs: vec![], tables: vec![] }
}

/// The answers for all functions, asked in this order.
fn ask(all: &[Arc<Facts>], order: impl Iterator<Item = usize>) -> HashMap<usize, u32> {
    let known: RefCell<HashMap<u32, u32>> = RefCell::default();
    order.map(|i| (i, lent(SymId(i as u32), &|s| all.get(s.0 as usize).cloned(), &|s| known.borrow().get(&s.0).copied(), &mut |s, k| {
        let old = known.borrow_mut().insert(s.0, k);
        assert!(old.is_none_or(|o| o == k), "another answer for {s:?}");
    }).kept)).collect()
}

/// It must not matter who is asked first, also in circles, and each answer is what the bodies say.
#[test]
fn the_order_of_the_questions_does_not_matter() {
    let mut x = 1u64;
    let mut below = |n: usize| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; (x % n as u64) as usize };
    for _ in 0..300 {
        let n = 1 + below(12);
        let mut stores = vec![vec![]; n];
        let mut calls = vec![vec![]; n];
        for i in 0..n {
            if below(4) == 0 { stores[i].push(below(3) as u32) }
            // One more than there are: nobody knows what that one does.
            for _ in 0..below(4) { calls[i].push((if below(12) == 0 { n } else { below(n) }, below(3), below(3) as u32)) }
        }
        let all: Vec<Arc<Facts>> = (0..n).map(|i| Arc::new(facts(&function(i, &stores[i], &calls[i])))).collect();
        let mut want: Vec<u32> = stores.iter().map(|s| s.iter().fold(0, |m, p| m | 1 << p)).chain([!0]).collect();
        for _ in 0..3 * n {
            for i in 0..n { for &(to, k, p) in &calls[i] { want[i] |= (want[to] >> k & 1) << p } }
        }
        for first in 0..n {
            let got = ask(&all, (0..n).map(|i| (i + first) % n));
            for i in 0..n { assert_eq!(got[&i], want[i], "function {i} of {calls:?}, asked from {first} on") }
        }
    }
}

/// The size of a function counts with the small ones that it calls, in a circle as seen from this one, whoever asks first.
#[test]
fn sizes_do_not_depend_on_who_asks() {
    let mut x = 7u64;
    let mut below = |n: usize| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; (x % n as u64) as usize };
    let mut circles = 0;
    for _ in 0..300 {
        let n = 2 + below(10);
        let calls: Vec<Vec<(usize, usize, u32)>> = (0..n).map(|i| (0..below(4)).map(|_| (below(n), 0, 3)).filter(|c| c.0 != i).collect()).collect();
        // Each writes to a place that nobody passed on, which weighs 1.
        let bodies: Vec<IrFn> = (0..n).map(|i| function(i, &vec![0; [1, 10, 60, 110, 130, 300][below(6)]], &calls[i])).collect();
        let all: Vec<Arc<Facts>> = bodies.iter().map(|f| Arc::new(facts(f))).collect();
        let mut leads = vec![vec![false; n]; n];
        for i in 0..n { for c in &calls[i] { leads[i][c.0] = true } }
        for k in 0..n { for i in 0..n { for j in 0..n { leads[i][j] |= leads[i][k] && leads[k][j] } } }
        circles += (0..n).filter(|&i| leads[i][i]).count();
        // `seen`: those of the circle of the one that is asked for. The limit is 120 + 150 + 8 * 5.
        type Calls = Vec<Vec<(usize, usize, u32)>>;
        fn want(i: usize, calls: &Calls, leads: &[Vec<bool>], stores: &[u32], seen: &mut HashMap<usize, Option<u32>>) -> Option<u32> {
            if let Some(w) = seen.get(&i) { return *w }
            seen.insert(i, None);
            let mut w = stores[i] + 5 * calls[i].len() as u32;
            for c in &calls[i] {
                if w > 310 { break }
                let inner = if leads[c.0][i] { want(c.0, calls, leads, stores, seen) } else { want(c.0, calls, leads, stores, &mut HashMap::new()) };
                if let Some(k) = inner.filter(|k| *k <= 120) { w = w - 5 + k }
            }
            seen.insert(i, (w <= 310).then_some(w));
            seen[&i]
        }
        let stores: Vec<u32> = bodies.iter().map(|f| f.insts.iter().filter(|i| matches!(i, Inst::Store { .. })).count() as u32).collect();
        for first in 0..n {
            let known: RefCell<HashMap<u32, Size>> = RefCell::default();
            for i in (0..n).map(|i| (i + first) % n) {
                let got = size(SymId(i as u32), Some(false), &|s| all.get(s.0 as usize).cloned(), &|s| known.borrow().get(&s.0).copied(), &mut |s, k| {
                    assert!(known.borrow_mut().insert(s.0, k).is_none(), "{s:?} was known already");
                });
                assert_eq!((got.weight != Size::NEVER).then_some(got.weight), want(i, &calls, &leads, &stores, &mut HashMap::new()), "function {i} of {calls:?} with {stores:?}, asked from {first} on");
            }
        }
    }
    assert!(circles > 100, "{circles}");
}

/// No limit in how many functions stand between, and none of the stack.
#[test]
fn addresses_go_a_long_way() {
    let n = 100_000;
    for keeps in [false, true] {
        let all: Vec<Arc<Facts>> = (0..n).map(|i| Arc::new(facts(&if i + 1 < n { function(i, &[], &[(i + 1, 1, 1)]) } else { function(i, if keeps { &[1] } else { &[] }, &[]) }))).collect();
        assert_eq!(ask(&all, [0, n - 1].into_iter()), HashMap::from([(0, 2 * keeps as u32), (n - 1, 2 * keeps as u32)]));
        // Each is only a call and what the last one weighs.
        assert_eq!(size(SymId(0), None, &|s| all.get(s.0 as usize).cloned(), &|_| None, &mut |_, _| {}).weight, keeps as u32);
    }
}

/// A place for the result is never kept, and what stays unwritten is passed on.
#[test]
fn promises_count() {
    let mut f = function(0, &[0, 1], &[]);
    f.promises = vec![Promise { param: 0, size: 16, unique: true, out: true }, Promise { param: 2, size: 8, unique: false, out: false }];
    let l = lent(SymId(0), &|_| Some(Arc::new(facts(&f))), &|_| None, &mut |_, _| {});
    assert_eq!((l.kept, l.fixed), (2, vec![(2, 8)]));
}
