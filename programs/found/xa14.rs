// Fault (Low, old: tovi68 too, but in a function repaired by e5abb084..7ab98ea3): `BufReader::read_to_string` into a string that is not empty returns the number the inner reader claims; Rust returns the length of the text read. Only with a reader that lies.
// Place: crates/tovi_front/src/io.tovi:620.
// Cure: when `buf` is not empty and all went well, return `bytes.len()`. With an empty `buf` Rust returns the claimed number as well: keep that.
// How to see it: rustc `Ok(3) "sabc"`; Tovi `Ok(77) "sabc"`.
use std::io::{self, BufRead, BufReader, Read};
struct R(bool);
impl Read for R {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> { if self.0 { return Ok(0); } self.0 = true; b[..3].copy_from_slice(b"abc"); Ok(3) }
    fn read_to_end(&mut self, _: &mut Vec<u8>) -> io::Result<usize> { Ok(74) }
}
fn main() {
    let mut b = BufReader::new(R(false));
    b.fill_buf().unwrap();
    let mut s = String::from("s");
    let r = b.read_to_string(&mut s);
    println!("{r:?} {s:?}");
}
