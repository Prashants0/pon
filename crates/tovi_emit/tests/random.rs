//! Random functions: the allocation is checked symbolically, then the code
//! runs and is compared with the interpreter.
//! TOVI_SEEDS=first..last tries other seeds, TOVI_SURVEY=1 only lists failures,
//! TOVI_SHOW=1 prints everything before it runs.
#![cfg(target_arch = "aarch64")]
mod common;
use common::Seed;
use common::load::{Image, Ran};
use common::random::{self, Rng};
use tovi_ir::*;

/// Returns (ran to a value, panicked, skipped).
fn check(seed: u64, runs: usize, survey: bool) -> [usize; 3] {
    let _seed = Seed::new(seed);
    let (funcs, sigs) = random::program(seed);
    let size = funcs.iter().map(|f| f.nodes.len()).sum::<usize>();
    let mut compiled: Vec<(SymId, CompiledFn)> = vec![];
    for f in &funcs {
        tovi_ssa::verify::verify(f).unwrap_or_else(|e| panic!("invalid test function: {e}\n{}", common::show(f)));
        // Some seeds are for the allocator's fallbacks.
        let force = match seed % 8 { 3 => 1, 6 => 2, _ => 0 };
        match tovi_emit::emit_limited(f, force) {
            Ok(c) => {
                if force == 0 { assert_eq!(c, tovi_emit::emit(f), "output depends on earlier functions"); }
                compiled.push((f.sym, c));
            }
            Err(e) => {
                if survey { println!("BAD ALLOCATION {size} nodes, seed {seed}: {}", e.lines().next().unwrap()); return [0; 3]; }
                panic!("allocation is wrong: {e}\n{}", common::show(f));
            }
        }
    }
    if std::env::var_os("TOVI_SHOW").is_some() { for (f, (_, c)) in funcs.iter().zip(&compiled) { eprintln!("{}\n{}", common::show(f), common::disassemble(c)); } }
    let all = common::with_helpers(&funcs);
    let image = Image::new(&compiled, false);
    let mut r = Rng(!seed);
    let mut count = [0; 3];
    for (f, sig) in funcs.iter().zip(&sigs).filter(|p| p.1.refs.is_empty()) {
        for _ in 0..runs {
            let args: Vec<u64> = sig.params.iter().map(|&t| random::value(&mut r, t)).collect();
            let Some(want) = common::expected(&all, f.sym, &args, 3000) else { count[2] += 1; continue };
            count[matches!(want.0, Ran::Panic { .. }) as usize] += 1;
            let got = common::native(&image, f, &args);
            if got != want {
                if survey { println!("WRONG RESULT {size} nodes, seed {seed}"); return count; }
                for (f, (_, c)) in funcs.iter().zip(&compiled) { println!("{}\n{}", common::show(f), common::disassemble(c)); }
                panic!(
                    "seed {seed} fn {:?} args {args:x?}\n expected {:x?} {:?}\n      got {:x?} {:?}",
                    f.sym, want.0, String::from_utf8_lossy(&want.1), got.0, String::from_utf8_lossy(&got.1)
                );
            }
        }
    }
    count
}

#[test]
fn random_functions() {
    let seeds = std::env::var("TOVI_SEEDS").unwrap_or(if cfg!(debug_assertions) { "0..1000" } else { "0..4000" }.into());
    let survey = std::env::var_os("TOVI_SURVEY").is_some();
    let (a, b) = seeds.split_once("..").unwrap();
    let mut total = [0; 3];
    for seed in a.parse::<u64>().unwrap()..b.parse().unwrap() {
        for (t, n) in total.iter_mut().zip(check(seed, 4, survey)) { *t += n; }
    }
    println!("{} runs returned, {} panicked, {} skipped", total[0], total[1], total[2]);
    // A few seeds, to look at a failure, need not cover anything.
    if b.parse::<u64>().unwrap() - a.parse::<u64>().unwrap() >= 1000 { assert!(total[0] > total[2] && total[1] > 0); }
}

/// The fallbacks tried above are really different code.
#[test]
fn fallbacks_differ() {
    let mut differ = [0; 2];
    for seed in 0..200 {
        for f in &random::program(seed).0 {
            for force in [1, 2] { differ[force as usize - 1] += (tovi_emit::emit_limited(f, force).unwrap() != tovi_emit::emit(f)) as usize; }
        }
    }
    println!("{differ:?}");
    assert!(differ.iter().all(|&n| n > 50));
}
