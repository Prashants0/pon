// Valid Rust refused: IntoInnerError<W> does not implement std::error::Error (io.tovi),
// so `bw.into_inner()?` in a function returning Result<_, Box<dyn std::error::Error>> fails to compile.
use std::io::{self, Write, BufWriter, ErrorKind};
#[derive(Debug)]
struct FailW;
impl Write for FailW {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> { Err(io::Error::from(ErrorKind::BrokenPipe)) }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut bw = BufWriter::with_capacity(8, FailW);
    bw.write_all(b"hi")?;
    let _ = bw.into_inner()?;
    Ok(())
}
fn main() {
    println!("{:?}", run());
}
