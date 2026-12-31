//! Time must grow about in line with the size of the function, whatever its shape.
mod common;
use common::build::Fun;
use tovi_ir::*;
use tovi_opt::{Options, optimize};
use std::time::Instant;

fn lower(src: &str) -> IrFn {
    let items = tovi_front::scan(src).unwrap_or_else(|d| panic!("{d:?}"));
    let mut sigs = tovi_front::Sigs::new();
    for i in &items { let s = sigs.intern(&i.name); sigs.set(s, Some(i.sig.clone())) }
    let i = &items[0];
    match tovi_front::lower_fn(&src[i.start as usize..i.end as usize], i, &sigs) { Ok(l) => l.ir, Err(d) => panic!("{d:?}") }
}

/// Programs of `n` repeated pieces.
fn shapes(n: usize) -> Vec<(&'static str, String)> {
    let body = |f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<String>();
    vec![
        ("straight", format!("fn f(a: u64, b: u64) -> u64 {{ let mut x = a; {} x }}", body(&|i| format!("x = x * b + {i}; x ^= x >> {};", i % 60 + 1)))),
        ("branches", format!("fn f(a: u64, b: u64) -> u64 {{ let mut x = a; let mut y = b; {} x + y }}", body(&|i| format!("if x % {} == 1 {{ x += y / 3; print!(\"a\"); }} else {{ y = y.wrapping_mul({i}); }}", i % 9 + 2)))),
        ("loops", format!("fn f(a: u64, b: u64) -> u64 {{ let mut x = a; {} x }}", body(&|i| format!("let mut i = 0u32; while i < {} {{ x ^= b * {i}; i += 1; if x == 9 {{ break; }} }}", i % 7 + 1)))),
        ("locals", format!("fn f(a: u64, b: u64) -> u64 {{ {} let mut s = 0; {} s }}", body(&|i| format!("let v{i} = if a > {i} {{ b + {i} }} else {{ print!(\"b\"); a }};")), body(&|i| format!("s ^= v{i};")))),
        ("returns", format!("fn f(a: u64, b: u64) -> u64 {{ {} b }}", body(&|i| format!("if a == {i} {{ return b * {i}; }}")))),
        ("in loop", format!("fn f(a: u64, b: u64) -> u64 {{ let mut x = a; let mut i = 0u64; while i < b {{ {} i += 1; }} x }}", body(&|i| format!("if x & {} != 0 {{ x += b * {i}; continue; }}", i + 1)))),
        ("nested", {
            let d = n.min(60) / 2;
            let one = |i: usize| format!("let mut i{i} = 0u32; while i{i} < 2 {{ i{i} += 1; x = x.wrapping_add(a * b);");
            format!("fn f(a: u64, b: u64) -> u64 {{ let mut x = a; {} x }}", (0..n / d).map(|_| (0..d).map(one).collect::<String>() + &"}".repeat(d)).collect::<String>())
        }),
    ]
}

/// Functions of `n` repeated pieces that work on memory.
fn memory_shapes(n: usize) -> Vec<(&'static str, IrFn)> {
    let start = || {
        let mut f = Fun::new(0, &[Ty::Usize, Ty::Usize], Ty::Usize);
        let s = f.slot(64, 8);
        let (at, x) = (f.at(s), f.arg(1));
        for i in 0..8 { f.store(Ty::Usize, at, i * 8, x) }
        (f, s)
    };
    // Fields of a struct in a slot, or at an address, changed in branches.
    let fields = |own: bool, leave: bool| {
        let (mut f, s) = start();
        for i in 0..n as u32 {
            let at = if own { f.at(s) } else { f.arg(0) };
            let (a, b) = (f.load(Ty::Usize, at, (i % 8 * 8) as i32), f.load(Ty::Usize, at, (i % 5 * 8) as i32));
            let c = f.cmp(CmpOp::Lt, Ty::Usize, a, b);
            f.branch(0, c, i * 2 + 1, i * 2 + 2);
            let (at, p, k) = (f.at(s), f.arg(0), f.u(i as u64));
            f.store(Ty::Usize, at, (i % 7 * 8) as i32, k);
            f.store(Ty::Usize, p, (i % 3 * 8) as i32, k);
            if leave { f.ret(Some(k)); } else { f.jump(0, i * 2 + 2) }
        }
        let at = f.at(s);
        let v = f.load(Ty::Usize, at, 0);
        f.ret(Some(v))
    };
    let copies = {
        let (mut f, mut s) = start();
        for i in 0..n {
            let t = f.slot(64, 8);
            let (to, from, k) = (f.at(t), f.at(s), f.u(i as u64));
            f.copy(to, from, 64);
            f.store(Ty::Usize, to, (i % 8 * 8) as i32, k);
            s = t;
        }
        let at = f.at(s);
        let v = f.load(Ty::Usize, at, 0);
        f.ret(Some(v))
    };
    let arrays = {
        let (mut f, s) = start();
        let i = f.local(Ty::Usize);
        for k in 0..n as u32 {
            let zero = f.u(0);
            f.set(i, zero);
            f.jump(0, k * 3 + 1);
            f.head(i, |f| f.u(8), k * 3 + 2, k * 3 + 3);
            let (at, p, x, len) = (f.at(s), f.arg(0), f.get(i), f.u(8));
            let (a, b) = (f.element(at, x, len, 8), f.element(p, x, len, 8));
            let v = f.load(Ty::Usize, a, 0);
            f.store(Ty::Usize, b, 0, v);
            f.store(Ty::Usize, a, 0, x);
            f.next(i, k * 3 + 1);
        }
        let v = f.arg(1);
        f.ret(Some(v))
    };
    vec![("fields", fields(true, false)), ("pointer", fields(false, false)), ("leaving", fields(true, true)), ("copies", copies), ("arrays", arrays)]
}

#[test]
fn time_is_near_linear() {
    let time = |f: &IrFn, options: Options| {
        (0..3).map(|_| {
            let t = work();
            let r = optimize(f, &|_| None, options);
            let t = work() - t;
            tovi_ssa::verify::verify(&r.func).unwrap();
            t
        }).fold(f64::MAX, f64::min)
    };
    let (small, large) = if cfg!(debug_assertions) { (60, 300) } else { (300, 3000) };
    std::thread::Builder::new().stack_size(64 << 20).spawn(move || {
        let all = |n| shapes(n).into_iter().map(|(name, s)| (name, lower(&s))).chain(memory_shapes(n)).collect::<Vec<_>>();
        for ((name, a), (_, b)) in all(small).into_iter().zip(all(large)) {
            for overflow_checks in [true, false] {
                let options = Options { overflow_checks, ..Options::default() };
                let (ta, tb) = (time(&a, options), time(&b, options));
                let growth = (tb / b.insts.len() as f64) / (ta / a.insts.len() as f64);
                eprintln!("{name:<9} {:>6} instructions {:>8.0} µs, {:>6} instructions {:>8.0} µs: {:.2} times the time per instruction", a.insts.len(), ta * 1e6, b.insts.len(), tb * 1e6, growth);
                if growth > 2.0 {
                    let mut last = Instant::now();
                    tovi_opt::optimize_traced(&b, &|_| None, options, &mut |pass, _| { eprint!("  {pass} {} µs", last.elapsed().as_micros()); last = Instant::now() });
                    eprintln!();
                }
                assert!(cfg!(debug_assertions) || growth < 4.0, "{name} grows too fast");
            }
        }
    }).unwrap().join().unwrap();
}

/// Seconds of processor time of this thread, so that a busy computer does not make a test fail.
fn work() -> f64 {
    unsafe extern "C" { fn clock_gettime(clock: i32, time: *mut [i64; 2]) -> i32; }
    const THREAD_CPUTIME: i32 = if cfg!(target_os = "macos") { 16 } else { 3 };
    let mut time = [0; 2];
    assert_eq!(unsafe { clock_gettime(THREAD_CPUTIME, &mut time) }, 0);
    time[0] as f64 + time[1] as f64 / 1e9
}
