// Fault (Medium, old: tovi68 too; same class as yl03): `BufRead::read_line` (and `lines()`, `Box<dyn BufRead>`) calls the reader's own `read_until`; Rust never does.
// Place: crates/tovi_front/src/io.tovi:369 (`self.read_until(10, &mut bytes)`).
// Cure: put the body of the trait's `read_until` into a free function (like `read_all`) and call that from both.
// How to see it: rustc `Ok(9) "abline one\n"` and `Ok(2) "x\n"`; Tovi 826e0cff9 `[own] Ok(5) "abX"` and `[own] Ok(5) "X"`.
use std::io::{self, BufRead, Read};
struct R(&'static [u8]);
impl Read for R { fn read(&mut self, b: &mut [u8]) -> io::Result<usize> { self.0.read(b) } }
impl BufRead for R {
    fn fill_buf(&mut self) -> io::Result<&[u8]> { Ok(self.0) }
    fn consume(&mut self, n: usize) { self.0 = &self.0[n..]; }
    fn read_until(&mut self, _: u8, buf: &mut Vec<u8>) -> io::Result<usize> { print!("[own] "); buf.push(b'X'); self.0 = b""; Ok(5) }
}
fn main() {
    let mut s = String::from("ab");
    let r = R(b"line one\nline two\n").read_line(&mut s);
    println!("{r:?} {s:?}");
    let mut b: Box<dyn BufRead> = Box::new(R(b"x\ny\n"));
    s.clear();
    let r = b.read_line(&mut s);
    println!("{r:?} {s:?}");
}
