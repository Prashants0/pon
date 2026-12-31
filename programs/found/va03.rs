// Silent wrong result: IoWrite::write_fmt (io.tovi) ignores args.failed.
// When a Display impl returns Err(fmt::Error) inside write!(io_writer, ...), rustc panics (exit 101),
// while Tovi silently returns Ok(()) with truncated bytes written.
use std::io::Write;
use std::fmt;
struct BadFmt;
impl fmt::Display for BadFmt {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result { Err(fmt::Error) }
}
fn main() {
    let mut v: Vec<u8> = Vec::new();
    let r = write!(&mut v, "a{}b", BadFmt);
    println!("res={:?} v={:?}", r, v);
}
