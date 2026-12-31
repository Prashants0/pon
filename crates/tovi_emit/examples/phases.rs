//! Where compile time goes. cargo run --release -p tovi_emit --example phases
#[cfg(not(target_arch = "aarch64"))]
fn main() {}

#[cfg(target_arch = "aarch64")]
#[path = "../tests/common/mod.rs"]
mod common;
#[cfg(target_arch = "aarch64")]
fn main() { aarch64::main(); }

#[cfg(target_arch = "aarch64")]
mod aarch64 {
use super::common;
use common::Builder;
use common::load::CLOBBER1;
use tovi_ir::*;
use tovi_ssa::{Func, Value};
use std::time::Instant;

/// A chain of diamonds over `live` values that change slowly.
pub fn diamonds(blocks: usize, live: usize, call: bool) -> Func {
    let u = Ty::U64;
    let (mut b, p) = Builder::new(0, &[u, u], u);
    let mut vals: Vec<Value> = (0..live).map(|k| b.bini(BinOp::Mul, p[k % 2], k as i64 + 3, false)).collect();
    for k in 0..blocks {
        let c = b.cmpi(CmpOp::Lt, vals[k % live], k as i64);
        let ((s, _), (t, _), (j, q)) = (b.block(&[], 0), b.block(&[], 0), b.block(&[u], 0));
        b.branch(c, (s, &[]), (t, &[]));
        b.at(s);
        let x = b.bin(BinOp::Add, vals[(k * 7) % live], vals[(k * 3 + 1) % live], false);
        b.jump(j, &[x]);
        b.at(t);
        let y = if call { b.call(CLOBBER1, &[vals[k % live]], u) } else { b.bini(BinOp::Xor, vals[k % live], 5, false) };
        b.jump(j, &[y]);
        b.at(j);
        vals[(k * 5) % live] = q[0];
    }
    let mut s = vals[0];
    for &v in &vals[1..] { s = b.bin(BinOp::Xor, s, v, false); }
    b.ret(s);
    b.f
}

pub fn main() {
    println!("{:<34}{:>9}{:>9}{:>9}{:>9}{:>9}{:>10}", "us", "nodes", "cfg", "select", "allocate", "output", "ns/node");
    let show = |name: &str, f: &Func| {
        let rounds = (200_000 / f.nodes.len()).clamp(1, 1000);
        let mut best = [f64::MAX; 4];
        let start = Instant::now();
        for _ in 0..rounds {
            let t = tovi_emit::timings(f);
            for (b, t) in best.iter_mut().zip(t) { *b = b.min(t); }
            if start.elapsed().as_secs() > 5 { break; }
        }
        println!("{name:<34}{:>9}{:>9.1}{:>9.1}{:>9.1}{:>9.1}{:>10.0}", f.nodes.len(), best[0] * 1e6, best[1] * 1e6, best[2] * 1e6, best[3] * 1e6, best.iter().sum::<f64>() * 1e9 / f.nodes.len() as f64);
    };
    for k in common::kernels::all() { show(k.name, &k.funcs[0]); }
    for (blocks, live, call) in [(300, 8, false), (5000, 8, false), (20_000, 8, false), (300, 30, true), (5000, 30, true), (20_000, 30, true), (300, 200, true), (5000, 200, true), (20_000, 200, true)] {
        show(&format!("{blocks} diamonds, {live} live, calls {call}"), &diamonds(blocks, live, call));
    }
}
}
