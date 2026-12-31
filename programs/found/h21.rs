// a: --release only: panics where Rust wraps to 0.
// rustc 1.100.1: exit 101: thread 'main' (25609473) panicked at /rustc/20ddd01716a87c0fcf06ae4752d85a4abc15bcdf/library/core/src/num/mod.rs:590:5: attempt to add with overflow; -O: prints `0`
// Tovi: exit 101: panicked at fx/h21.tovi:1:95: attempt to add with overflow
// Place: std.tovi `next_power_of_two` always panics.
fn main() { let v = [200u8]; println!("{}", v[0].next_power_of_two()); }
