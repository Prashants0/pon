//! Show what the optimizer does to a program.
//!
//!     ssa FILE.tovi [-v] [--release] [--passes N] [--only NAME]
//!     ssa --measure FILE.tovi..
//!
//! The first form prints the SSA of every function (with -v after every pass),
//! node counts and times. The second runs the programs in the interpreter and
//! estimates how many instructions they take without each pass.
use tovi_ir::{IrFn, SymId};
use tovi_opt::{Options, optimize, optimize_traced, pass};
use tovi_ssa::{Func, interp::{Interp, Stop}};
use std::collections::HashMap;
use std::time::Instant;

struct Program { names: Vec<String>, fns: Vec<IrFn>, main: SymId }

fn load(path: &str) -> Program {
    let src = std::fs::read_to_string(path).unwrap_or_else(|e| { eprintln!("{path}: {e}"); std::process::exit(2) });
    let fail = |d: Vec<tovi_ir::Diag>| -> ! { for d in d { eprintln!("{path}: {}: {}", d.code, d.message) } std::process::exit(1) };
    let items = tovi_front::scan(&src).unwrap_or_else(|d| fail(d));
    let mut sigs = tovi_front::Sigs::new();
    for i in &items { let s = sigs.intern(&i.name); sigs.set(s, Some(i.sig.clone())) }
    let mut fns = items.iter().filter(|i| i.is_fn()).map(|i| match tovi_front::lower_fn(&src[i.start as usize..i.end as usize], i, &sigs) { Ok(l) => l.ir, Err(d) => fail(d) }).collect();
    tovi_front::complete(&mut fns, &sigs);
    let main = sigs.lookup("main").map_or_else(|| { eprintln!("{path}: no main"); std::process::exit(1) }, |m| m.0);
    Program { names: fns.iter().map(|f| sigs.name(f.sym).to_string()).collect(), fns, main }
}

fn count(f: &Func) -> usize {
    f.blocks.iter().map(|b| b.nodes.iter().filter(|&&v| !matches!(f.node(v).op, tovi_ssa::Op::Const(_) | tovi_ssa::Op::SlotAddr(_) | tovi_ssa::Op::StrAddr(_) | tovi_ssa::Op::TableAddr(_))).count()).sum()
}

/// Instructions that a good code generator would need for a block, with a
/// division counted as 8 because it takes that much longer.
fn cost(f: &Func, b: usize, uses: &[u32]) -> u64 {
    use tovi_ir::{BinOp, Ty};
    use tovi_ssa::{Op, Term};
    let bl = &f.blocks[b];
    let once = |v: tovi_ssa::Value| uses[v.0 as usize] == 1;
    let zero = |v: tovi_ssa::Value| matches!(f.node(v).op, Op::Const(0));
    // A multiplication or constant shift that an addition takes in.
    let folds = |v: tovi_ssa::Value| once(v) && match f.node(v).op {
        Op::Bin { op: BinOp::Mul, trap: false, .. } => true,
        Op::Bin { op: BinOp::Shl | BinOp::Shr, b, trap: false, .. } => matches!(f.node(b).op, Op::Const(_)),
        _ => false,
    };
    let checked = |ty: Ty| if ty.is_signed() { 3 } else { 1 };
    let mut total = 0;
    for &v in &bl.nodes {
        let n = f.node(v);
        total += match n.op {
            Op::Const(_) | Op::Param | Op::SlotAddr(_) => 0,
            Op::Bin { op, .. } if n.ty == Ty::F64 => match op { BinOp::Div => 8, BinOp::Rem => 30, _ => 1 },
            Op::Float { op: tovi_ir::FloatOp::Sqrt, .. } => 8,
            Op::CallC { .. } => 20,
            // Two registers at a time, loaded and stored.
            Op::Copy { size, .. } => 2 * size.div_ceil(16) as u64,
            Op::Bounds { .. } => 2,
            Op::Bin { op: BinOp::Div, .. } => 8 + checked(n.ty),
            Op::Bin { op: BinOp::Rem, .. } => 9 + checked(n.ty),
            Op::DivUnchecked { .. } => 8,
            Op::RemUnchecked { .. } => 9,
            Op::Bin { op: BinOp::Mul, trap: true, .. } => if n.ty.bits() == 32 { 3 } else { 4 },
            Op::Bin { trap: true, .. } | Op::Neg { trap: true, .. } => 2,
            Op::Bin { op: BinOp::Add, a, b, .. } => !(folds(a) || folds(b)) as u64,
            Op::Bin { op: BinOp::Sub, b, .. } => !folds(b) as u64,
            Op::Cast(a) => (f.ty(a) == Ty::I32 && n.ty.bits() == 64) as u64,
            // Compare and branch in one.
            Op::Cmp { op: tovi_ir::CmpOp::Eq | tovi_ir::CmpOp::Ne, b, .. } if once(v) && zero(b) && matches!(bl.term, Term::Branch { cond, .. } if cond == v) => 0,
            Op::Call { args, .. } | Op::CallAt { args } => 6 + args.len as u64,
            Op::PrintStr(_) | Op::PrintVal(_) | Op::PrintFixed { .. } | Op::PrintBytes { .. } => 10,
            _ => 1,
        };
    }
    let next = |t: tovi_ssa::BlockId| t.0 as usize == b + 1;
    total + match &bl.term {
        Term::Jump(e) => !next(e.to) as u64,
        Term::Branch { then, els, .. } => 1 + !(next(then.to) || next(els.to)) as u64,
        _ => 1,
    }
}

/// Run a program and add up the cost of every block it passes through.
fn real(p: &Program, o: Options) -> (u64, String) {
    let body = |s: SymId| p.fns.iter().find(|f| f.sym == s);
    let plain: HashMap<SymId, Func> = p.fns.iter().map(|f| (f.sym, optimize(f, &body, o).func)).collect();
    // The interpreter counts nodes, so give every block as many more as it costs.
    let heavy: HashMap<SymId, Func> = plain.iter().map(|(&s, f)| {
        let mut uses = vec![0; f.nodes.len()];
        for b in &f.blocks {
            for &v in &b.nodes { f.node(v).op.operands(&f.pool, |u| uses[u.0 as usize] += 1) }
            if let tovi_ssa::Term::Branch { cond: v, .. } | tovi_ssa::Term::Return(Some(v)) = b.term { uses[v.0 as usize] += 1 }
            for e in b.term.edges() { e.args.iter().for_each(|v| uses[v.0 as usize] += 1) }
        }
        let mut g = f.clone();
        for b in 0..f.blocks.len() {
            for _ in 0..cost(f, b, &uses) {
                g.nodes.push(tovi_ssa::Node { op: tovi_ssa::Op::Const(0), ty: tovi_ir::Ty::U64 });
                g.blocks[b].nodes.push(tovi_ssa::Value(g.nodes.len() as u32 - 1));
            }
        }
        (s, g)
    }).collect();
    let run = |map: &HashMap<SymId, Func>| std::thread::scope(|s| std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, || {
        let mut i = Interp::new(map, 1 << 32);
        match i.call(p.main, &[]) { Ok(_) => {} Err(e @ Stop::Panic(..)) => i.state.stdout += &format!("{e:?}"), Err(e) => panic!("{e:?}") }
        ((1 << 32) - i.state.steps, i.state.stdout)
    }).unwrap().join().unwrap());
    let (less, out) = run(&plain);
    (run(&heavy).0 - less, out)
}

fn measure(files: &[String]) {
    for checks in [false, true] {
        println!("\nEstimated ARM64 instructions run (a division counts as 8), overflow checks {}", if checks { "on" } else { "off" });
        print!("{:<10}{:>9}{:>9}{:>7}", "", "none", "all", "all%");
        for (_, n) in pass::ALL { print!("{:>10}", format!("-{n}")) }
        println!();
        let mut sums = vec![0.0; pass::ALL.len() + 1];
        for file in files {
            let p = load(file);
            let at = |passes| real(&p, Options { overflow_checks: checks, passes });
            let (none, all) = (at(0), at(u32::MAX));
            assert_eq!(none.1, all.1, "{file}: output differs");
            let name = file.rsplit('/').next().unwrap_or(file).trim_end_matches(".tovi");
            print!("{name:<10}{:>9}{:>9}{:>6.0}%", none.0, all.0, 100.0 * all.0 as f64 / none.0 as f64);
            sums[0] += (all.0 as f64 / none.0 as f64).ln();
            for (i, (bit, _)) in pass::ALL.iter().enumerate() {
                let without = at(!bit);
                assert_eq!(without.1, all.1, "{file}: output differs");
                let r = without.0 as f64 / all.0 as f64;
                sums[i + 1] += r.ln();
                print!("{:>9.1}%", (r - 1.0) * 100.0);
            }
            println!();
        }
        let mean = |s: f64| (s / files.len() as f64).exp();
        print!("{:<10}{:>9}{:>9}{:>6.0}%", "mean", "", "", mean(sums[0]) * 100.0);
        for s in &sums[1..] { print!("{:>9.1}%", (mean(*s) - 1.0) * 100.0) }
        println!("\n(the columns on the right: how many more without that pass)");
    }
}

fn main() {
    let (mut files, mut o, mut verbose, mut table, mut only) = (vec![], Options::default(), false, false, None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-v" => verbose = true,
            "--release" => o.overflow_checks = false,
            "--measure" => table = true,
            "--passes" => o.passes = args.next().and_then(|n| n.parse().ok()).expect("a number after --passes"),
            "--only" => only = args.next(),
            _ => files.push(a),
        }
    }
    if files.is_empty() { eprintln!("usage: ssa FILE.tovi [-v] [--release] [--passes N] [--only NAME] | ssa --measure FILE.tovi.."); std::process::exit(2) }
    if table { return measure(&files) }
    for file in &files {
        let p = load(file);
        let body = |s: SymId| p.fns.iter().find(|f| f.sym == s);
        for (f, name) in p.fns.iter().zip(&p.names) {
            if only.as_ref().is_some_and(|o| o != name) { continue }
            println!("== {name} (f{}), {} IR instructions", f.sym.0, f.insts.len());
            // Best of many runs; the time between two trace calls belongs to the second.
            let mut best: Vec<(&str, usize, f64)> = vec![];
            for _ in 0..2000 {
                let mut i = 0;
                let mut last = Instant::now();
                optimize_traced(f, &body, o, &mut |pass, g| {
                    let t = last.elapsed().as_secs_f64() * 1e6;
                    if i == best.len() { best.push((pass, count(g), t)) } else { best[i].2 = best[i].2.min(t) }
                    i += 1;
                    last = Instant::now();
                });
            }
            let mut first = true;
            let r = optimize_traced(f, &body, o, &mut |pass, g| if verbose { if first { println!() } first = false; println!("-- after {pass}\n{}", tovi_opt::print(g)) });
            if !verbose { println!("{}", tovi_opt::print(&r.func)) }
            println!("{:<10}{:>7}{:>10}", "pass", "nodes", "µs");
            for (pass, n, t) in &best { println!("{pass:<10}{n:>7}{t:>10.2}") }
            println!("{:<10}{:>7}{:>10.2}\n", "total", "", best.iter().map(|b| b.2).sum::<f64>());
        }
    }
}
