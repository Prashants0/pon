// rustc --edition=2024 (debug and -O): exits 0, prints "nested\n".
// Tovi (debug and --release): exits 0, prints "" (output lost; also leaks BufWriter.pending on every drop).
// BufWriter::drop (crates/tovi_front/src/io.tovi:114-115) calls emptied() on non-Box fields, which is a no-op in crates/tovi_front/src/lower/known.rs:353.
use std::io::{self, BufWriter, Write};
fn main() -> io::Result<()> {
    let mut w = BufWriter::new(BufWriter::new(io::stdout()));
    writeln!(w, "nested")?;
    Ok(())
}
