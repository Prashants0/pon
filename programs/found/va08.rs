// Different error vs panic: Cursor<Vec<u8>>::write at position u64::MAX with non-empty buf returns Err(InvalidInput)
// in Tovi (io.tovi cursor_write checked_add), whereas rustc --edition 2024 panics with capacity overflow (exit 101).
use std::io::{Write, Cursor};
fn main() {
    let mut c = Cursor::new(vec![1u8, 2]);
    c.set_position(u64::MAX);
    let r = c.write(b"a");
    println!("{:?} pos={} len={}", r.err().map(|e| e.kind()), c.position(), c.get_ref().len());
}
