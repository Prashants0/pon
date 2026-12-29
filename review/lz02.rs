// Fault (Medium): exp, exp2 and powf (f64 and f32) of a built program are slower than before and than rustc: exp and exp2 16-45 %, powf 6-29 %, depending on the processor.
// Place: crates/pon_link/src/elf.rs:49 linux_symbol_version: the GLIBC_2.17 versions are wrappers that check the result for errno.
// Cure: bind GLIBC_2.29/2.27 where the C library has it (weak version), the old one only otherwise. The bits are the same in both.
// How to see it: on Linux, `pon build --release lz02.rs -o a && ./a` beside rustc -O and beside `pon run --release lz02.rs`.
// Expected (rustc -O; `pon run --release` too): exp 3.7 ns, exp2 3.4, powf 11.8, f32: exp 3.3, powf 7.0.
// Got: 4.9, 4.8, 14.2, 4.7, 9.1. (On a second runner: 3.6, 3.3, 11.1, 3.3, 6.3 against 4.2, 3.8, 11.8, 4.4, 7.0.)
use std::time::Instant;
fn show(what: &str, t: Instant, s: f64) { println!("{what}: {:.2} ns ({s})", t.elapsed().as_nanos() as f64 / 2e7); }
fn main() {
    let n = 20_000_000u64;
    let (t, mut s) = (Instant::now(), 0.0f64); for i in 0..n { s += (i as f64 * 1e-6).exp(); } show("exp", t, s);
    let (t, mut s) = (Instant::now(), 0.0f64); for i in 0..n { s += (i as f64 * 1e-6).exp2(); } show("exp2", t, s);
    let (t, mut s) = (Instant::now(), 0.0f64); for i in 1..n { s += (i as f64).powf(1.3); } show("powf", t, s);
    let (t, mut s) = (Instant::now(), 0.0f32); for i in 0..n { s += (i as f32 * 1e-6).exp(); } show("exp f32", t, s as f64);
    let (t, mut s) = (Instant::now(), 0.0f32); for i in 1..n { s += (i as f32).powf(1.3); } show("powf f32", t, s as f64);
}
