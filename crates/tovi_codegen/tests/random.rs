//! Random programs, compared with the interpreter.
#![cfg(target_arch = "aarch64")]
mod common;
use common::load::{Image, Ran, clobbers};
use common::random::{self, Rng};
use tovi_ir::*;

/// Names the seed when the code generator itself panics.
struct Seed(u64);
impl Drop for Seed {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("failed with seed {}", self.0);
        }
    }
}

/// Returns (ran to a value, panicked, skipped).
fn check(seed: u64, runs: usize) -> [usize; 3] {
    let _seed = Seed(seed);
    let p = random::program(seed);
    let compiled: Vec<(SymId, CompiledFn)> = p.funcs.iter().map(|f| (f.sym, tovi_codegen::compile_fn(f))).collect();
    let image = Image::new(&compiled, false);
    let mut r = Rng(!seed);
    let mut count = [0; 3];
    let mut all = p.funcs.clone();
    all.extend(clobbers());
    for (f, sig) in p.funcs.iter().zip(&p.sigs) {
        if sig.refs.iter().any(|r| r.is_some()) {
            // Only other functions can call it.
            continue;
        }
        for _ in 0..runs {
            let args: Vec<u64> = sig.params.iter().map(|&t| random::value(&mut r, t)).collect();
            let Some([expected, got]) = common::both(&image, &all, f, &args, 100_000) else {
                count[2] += 1;
                continue;
            };
            count[matches!(expected.0, Ran::Panic { .. }) as usize] += 1;
            if got != expected {
                if std::env::var_os("TOVI_SURVEY").is_some() {
                    // Only list failures, to find the smallest.
                    println!("FAILED {} instructions, seed {seed}", p.funcs.iter().map(|f| f.insts.len()).sum::<usize>());
                    return count;
                }
                for (f, (_, c)) in p.funcs.iter().zip(&compiled) {
                    println!("fn {:?} locals {:?}", f.sym, f.locals);
                    for (n, b) in f.blocks.iter().enumerate() {
                        println!(" block {n} (depth {})", b.loop_depth);
                        for i in b.start..b.end {
                            println!("  v{i} = {:?}", f.insts[i as usize]);
                        }
                        println!("  {:?}", b.term);
                    }
                    println!("{}", common::disassemble(c));
                }
                panic!("seed {seed} fn {:?} args {args:x?}\n expected {expected:x?}\n      got {got:x?}", f.sym);
            }
        }
    }
    count
}

#[test]
fn random_programs() {
    // Some have several big arrays in a frame, which test threads have no room for.
    std::thread::Builder::new().stack_size(64 << 20).spawn(run).unwrap().join().unwrap();
}

fn run() {
    // TOVI_SEEDS=first..last tries others.
    let seeds = std::env::var("TOVI_SEEDS").unwrap_or("0..6000".into());
    let (a, b) = seeds.split_once("..").unwrap();
    let mut total = [0; 3];
    for seed in a.parse::<u64>().unwrap()..b.parse().unwrap() {
        for (t, n) in total.iter_mut().zip(check(seed, 4)) {
            *t += n;
        }
    }
    println!("{} runs returned, {} panicked, {} skipped", total[0], total[1], total[2]);
    assert!(total[0] > total[2] && total[1] > 0);
}
