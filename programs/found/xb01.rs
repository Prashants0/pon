// Panic vs Err in Write::write_fmt when formatting error and writer error occur together:
// IoWrite::write_fmt (io.tovi) receives an eagerly pre-formatted `args.text` buffer and sends it
// in one `write_all` call instead of streaming pieces. When the writer accepts `"pre"` (chunk 1)
// and returns Err(BrokenPipe) on `"X"` (chunk 2 written by BadFmt before Err(fmt::Error)),
// rustc --edition 2024 (debug and -O) returns Err(BrokenPipe) (exit 0), whereas Tovi merges `"preX"`
// into one write call that succeeds, sees `args.failed`, and panics (exit 101).
use std::fmt;
use std::io::{self, ErrorKind, Write};

struct BadFmt;
impl fmt::Display for BadFmt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("X")?;
        Err(fmt::Error)
    }
}
struct FailSecond { calls: usize }
impl Write for FailSecond {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.calls += 1;
        if self.calls >= 2 { return Err(io::Error::from(ErrorKind::BrokenPipe)); }
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}

fn main() {
    let mut w = FailSecond { calls: 0 };
    let r = write!(&mut w, "pre{}", BadFmt);
    println!("res={:?} calls={}", r.map_err(|e| e.kind()), w.calls);
}
