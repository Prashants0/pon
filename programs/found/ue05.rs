// rustc: exit 101, no output. Tovi 03c6e6b3 (and d5a445be): debug: exit 134 (SIGABRT), flushes and frees a BufWriter that was never made; --release right by luck. 569e96ca runs no drops on a panic, so not there.
use std::io::{BufWriter, Write};
fn check(k: usize) { if k == 1 { panic!("check"); } }
fn main() { check(std::env::args().count()); let mut w = BufWriter::new(std::io::stdout()); writeln!(w, "abc").unwrap(); }
