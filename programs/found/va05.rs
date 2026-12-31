// Silent wrong result: IoWrite::write_all and BufWriter::drain_buffer (io.tovi) do `at += n` without checking `n <= remaining`.
// When Write::write returns a count larger than buf.len(), rustc panics (exit 101), while Tovi returns Ok(()).
use std::io::{self, Write};
struct BadWrite;
impl Write for BadWrite {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> { Ok(buf.len() + 1) }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}
fn main() {
    println!("{:?}", BadWrite.write_all(b"abcd"));
}
