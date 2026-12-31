// Fault (Low): `reader.take(n).read_to_end(..)` on a BufReader leaves another number of bytes in the buffer than Rust, and
// the inner reader at another place. The bytes read and `stream_position` are right. Debug and release. Older than the
// review (15532cb0 too), not a fault of Seek.
// Place: the library's `read_to_end` for a `Take`: beyond 32 bytes it reads all of the rest in one large read, which goes
// around the buffer; Rust reads in pieces of 32 bytes at first (exact place not looked for).
// How to see it: tovi run --no-daemon ye04.rs
// expected (rustc): 36 12 48      got: 36 0 36
use std::io::{BufReader, Cursor, Read};
fn main() {
    let mut x = BufReader::with_capacity(16, Cursor::new(vec![7u8; 200]));
    let mut b = vec![];
    let n = Read::by_ref(&mut x).take(36).read_to_end(&mut b).unwrap();
    println!("{n} {} {}", x.buffer().len(), x.get_ref().position());
}
