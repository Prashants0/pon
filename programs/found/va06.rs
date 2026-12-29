// Wrong method dispatch: Box<R>, Box<W>, &mut R (BufRead), &mut W (Write), and BufReader do not forward
// provided trait methods (read_exact, read_to_end, read_to_string, read_until, read_line, write_all, write_fmt).
// Compare debug and --release output against rustc --edition 2024.
use std::io::{self, Read, BufRead, Write, BufReader};
struct R(Vec<&'static str>);
impl Read for R {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> { self.0.push("read"); Ok(0) }
    fn read_exact(&mut self, _: &mut [u8]) -> io::Result<()> { self.0.push("read_exact"); Ok(()) }
    fn read_to_end(&mut self, _: &mut Vec<u8>) -> io::Result<usize> { self.0.push("read_to_end"); Ok(0) }
    fn read_to_string(&mut self, _: &mut String) -> io::Result<usize> { self.0.push("read_to_string"); Ok(0) }
}
impl BufRead for R {
    fn fill_buf(&mut self) -> io::Result<&[u8]> { self.0.push("fill_buf"); Ok(&[]) }
    fn consume(&mut self, _: usize) { self.0.push("consume"); }
    fn read_until(&mut self, _: u8, _: &mut Vec<u8>) -> io::Result<usize> { self.0.push("read_until"); Ok(0) }
    fn read_line(&mut self, _: &mut String) -> io::Result<usize> { self.0.push("read_line"); Ok(0) }
}
struct W(Vec<&'static str>);
impl Write for W {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> { self.0.push("write"); Ok(b.len()) }
    fn flush(&mut self) -> io::Result<()> { self.0.push("flush"); Ok(()) }
    fn write_all(&mut self, _: &[u8]) -> io::Result<()> { self.0.push("write_all"); Ok(()) }
    fn write_fmt(&mut self, _: std::fmt::Arguments<'_>) -> io::Result<()> { self.0.push("write_fmt"); Ok(()) }
}
fn use_br<B: BufRead>(mut b: B) {
    let mut a = [0u8; 2]; let mut v = vec![]; let mut s = String::new();
    let _ = b.read_exact(&mut a);
    let _ = b.read_to_end(&mut v);
    let _ = b.read_to_string(&mut s);
    let _ = b.read_until(b'\n', &mut v);
    let _ = b.read_line(&mut s);
}
fn use_w<T: Write>(mut w: T) {
    let _ = w.write_all(b"hi");
    let _ = write!(w, "ok");
}
fn main() {
    let mut r = R(vec![]); use_br(&mut r); println!("mut_br={:?}", r.0);
    let mut br = Box::new(R(vec![])); use_br(&mut br); println!("box_br={:?}", br.0);
    let mut w = W(vec![]); use_w(&mut w); println!("mut_w={:?}", w.0);
    let mut bw = Box::new(W(vec![])); use_w(&mut bw); println!("box_w={:?}", bw.0);
    let mut buf = BufReader::with_capacity(4, R(vec![]));
    let mut v = vec![]; let _ = buf.read_to_end(&mut v);
    println!("bufreader={:?}", buf.into_inner().0);
}
