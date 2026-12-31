// Debug-mode overflow difference: Cursor::consume (io.tovi) uses `+` instead of wrapping/saturating,
// so consuming near u64::MAX panics in Tovi debug (exit 101) while rustc (debug and -O) prints pos=8.
use std::io::{BufRead, Cursor};
fn main() {
    let mut c = Cursor::new(b"abc".as_slice());
    c.set_position(u64::MAX - 1);
    c.consume(10);
    println!("pos={}", c.position());
}
