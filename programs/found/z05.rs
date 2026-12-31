// rustc --edition=2024 (debug and -O): exits 101, stdout "flushed-on-panic\n".
// Tovi (debug and --release): exits 101, stdout "" (aborting panic skips BufWriter::drop).
use std::io::{self, BufWriter, Write};
fn main() {
    let mut w = BufWriter::new(io::stdout());
    write!(w, "flushed-on-panic\n").unwrap();
    panic!("boom");
}
