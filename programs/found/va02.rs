// Silent wrong result & hidden error: BufWriter does not override Write::write_all (io.tovi).
// When buf.len() >= capacity and inner.write returns short counts, rustc calls inner.write_all directly
// (returning Err(BrokenPipe) with buf=[]), while Tovi loops BufWriter::write and buffers the tail, returning Ok(()).
use std::io::{self, Write, BufWriter, ErrorKind};
struct FailAt3 { out: Vec<u8>, left: usize }
impl Write for FailAt3 {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.left == 0 { return Err(ErrorKind::BrokenPipe.into()); }
        self.left -= 1;
        self.out.push(buf[0]);
        Ok(1)
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}
fn main() {
    let mut bw = BufWriter::with_capacity(4, FailAt3 { out: vec![], left: 3 });
    let r = bw.write_all(b"abcdef");
    println!("r={:?} buf={:?} out={:?}", r.err().map(|e| e.kind()), bw.buffer(), bw.get_ref().out);
}
