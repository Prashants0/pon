//! Random programs: every stage of the optimizer against an interpreter for
//! the IR. TOVI_CASES sets the number of programs, TOVI_SEED the first seed.
mod common;
use common::{End, compare, random::*, run_ir, stages};
use tovi_ir::SymId;
use tovi_opt::{Options, pass};
use tovi_ssa::{Func, Op};

fn number(name: &str, default: u64) -> u64 { std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(default) }

/// How much the programs give the optimizer to do, to see that they test
/// something: runs that return, and nodes that each pass took away.
#[derive(Default, Clone, Copy, Debug)]
struct Seen { runs: u64, returned: u64, promoted: u64, reused: u64, stores: u64, bounds: u64, bounds_left: u64, hoisted: u64, carried: u64, peeled: u64, chosen: u64, floats: u64 }

fn look(p: &Program, sym: SymId, args: &[Vec<u64>], s: &mut Seen) -> Result<(), String> {
    for a in args {
        s.runs += 1;
        s.returned += matches!(run_ir(&p.funcs, sym, a, true, 6000).1, End::Value(_)) as u64;
    }
    let count = |f: &Func, deep: bool, is: fn(&Op) -> bool| f.blocks.iter().filter(|b| !deep || b.loop_depth > 0).flat_map(|b| &b.nodes).filter(|v| is(&f.node(**v).op)).count() as u64;
    let load = |o: &Op| matches!(o, Op::Load { .. });
    let bounds = |o: &Op| matches!(o, Op::Bounds { .. });
    for f in &p.funcs {
        let mut all = stages(f, &p.funcs, Options::default())?;
        all.retain(|s| s.0 != "claims");
        for w in all.windows(2) {
            let less = |deep, is| count(&w[0].1, deep, is).saturating_sub(count(&w[1].1, deep, is));
            match w[1].0 {
                "promote" => s.promoted += less(false, load),
                "simplify" => { s.reused += less(false, load); s.bounds += less(false, bounds) }
                "clean" => s.stores += less(false, |o| matches!(o, Op::Store { .. })),
                "hoist" => s.hoisted += (0..w[0].1.blocks.len().min(w[1].1.blocks.len())).filter(|&b| {
                    let has = |f: &Func| f.blocks[b].nodes.iter().any(|&v| load(&f.node(v).op));
                    has(&w[0].1) && !has(&w[1].1)
                }).count() as u64,
                "carry" => s.carried += (w[1].1.slots.len() - w[0].1.slots.len()) as u64,
                "peel" => s.peeled += 1,
                // Stores that were behind a branch.
                "select" => {
                    let chosen = |f: &Func| f.blocks.iter().flat_map(|b| &b.nodes).filter(|v| matches!(f.node(**v).op, Op::Store { a, .. } if matches!(f.node(a).op, Op::Select { .. }))).count() as u64;
                    s.chosen += chosen(&w[1].1).saturating_sub(chosen(&w[0].1));
                }
                _ => {}
            }
        }
        if let Some((_, f, _)) = all.last() {
            s.bounds_left += count(f, false, bounds);
            s.floats += f.nodes.iter().filter(|n| n.ty == tovi_ir::Ty::F64 && !matches!(n.op, Op::Const(_))).count() as u64;
        }
    }
    Ok(())
}

fn check(seed: u64, seen: &mut Seen) -> Result<u32, String> {
    let p = program(seed);
    let mut r = Rng(seed ^ 0xABCD);
    let sym = SymId(p.funcs.len() as u32 - 1);
    let args = inputs(&mut r, &p.sigs[sym.0 as usize], 3);
    if seed % 16 == 0 { look(&p, sym, &args, seen).map_err(|e| format!("seed {seed}: {e}"))? }
    let mut done = 0;
    // Everything, nothing, one pass alone and one random set.
    let sets = [u32::MAX, 0, pass::ALL[r.below(pass::ALL.len())].0, r.next() as u32];
    for passes in sets {
        for overflow_checks in [true, false] {
            done += compare(&p.funcs, sym, &args, Options { overflow_checks, passes }, 6000)
                .map_err(|e| format!("seed {seed} passes {:#x} checks {overflow_checks}: {e}", passes & 131071))?;
        }
    }
    Ok(done)
}

#[test]
fn random_programs() {
    let n = number("TOVI_CASES", if cfg!(debug_assertions) { 600 } else { 20_000 });
    let first = number("TOVI_SEED", 1);
    let threads = 2;
    // Of all failures, the one with the shortest report is the easiest to read.
    let results: Vec<(u64, Vec<String>, Seen)> = std::thread::scope(|s| {
        let all: Vec<_> = (0..threads).map(|t| std::thread::Builder::new().stack_size(16 << 20).spawn_scoped(s, move || {
            let (mut total, mut bad, mut seen) = (0, vec![], Seen::default());
            for seed in (first + t..first + n).step_by(threads as usize) {
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(seed, &mut seen))) {
                    Ok(Ok(n)) => total += n as u64,
                    Ok(Err(e)) => bad.push(e),
                    Err(_) => bad.push(format!("seed {seed}: a pass panicked")),
                }
                if bad.len() >= 30 { break }
            }
            (total, bad, seen)
        }).unwrap()).collect();
        all.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let total: u64 = results.iter().map(|r| r.0).sum();
    for r in &results { eprintln!("{:?}", r.2) }
    let mut bad: Vec<String> = results.into_iter().flat_map(|r| r.1).collect();
    bad.sort_by_key(|e| e.len());
    if let Some(e) = bad.first() { panic!("{} failures, such as\n{e}", bad.len()) }
    eprintln!("{n} programs, {total} comparisons");
}
