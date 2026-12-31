// Fault (Low, old: tovi68 too): `Read::chain(..).read_to_end` reads through `read` and passes by the parts' own `read_to_end`; Rust calls both.
// Place: crates/tovi_front/src/io.tovi:781 (`impl Read for IoChain` has no `read_to_end`).
// Cure: add `read_to_end`: unless `done`, `n = first.read_to_end(buf)?; done = true`; then `n + second.read_to_end(buf)?`.
// How to see it: rustc `[own 2] [own 3] Ok(6) [111, 119, 110, 111, 119, 110]`; Tovi `Ok(5) [1, 0, 2, 1, 0]`.
use std::io::{self, Read};
struct R(u8);
impl Read for R {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> { if self.0 == 0 { return Ok(0); } self.0 -= 1; b[0] = self.0; Ok(1) }
    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> io::Result<usize> { print!("[own {}] ", self.0); buf.extend_from_slice(b"own"); self.0 = 0; Ok(3) }
}
fn main() {
    let mut v = vec![];
    let r = R(2).chain(R(3)).read_to_end(&mut v);
    println!("{r:?} {v:?}");
}
