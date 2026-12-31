// Silent wrong result: Read::read_exact (io.tovi) does `at += n` without checking `n <= buf.len() - at`.
// When Read::read returns a count larger than buf.len(), rustc panics (exit 101), while Tovi returns Ok(()).
use std::io::{self, Read};
struct BadRead;
impl Read for BadRead {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> { Ok(buf.len() + 1) }
}
fn main() {
    let mut b = [0u8; 4];
    println!("{:?}", BadRead.read_exact(&mut b));
}
