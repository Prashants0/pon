// Both debug and release: rustc rejects E0597 (a `BufWriter` writes to what it borrows when it goes away, here after that is freed), Tovi accepted and died with signal 6.
use std::io::Write;
fn main() {
    let mut h;
    let mut c = vec![1u8];
    h = std::io::BufWriter::new(&mut c);
    h.write_all(b"after free").unwrap();
}
