// Run as: ./prog | head -n 1 >/dev/null (and with `trap '' PIPE`).
// rustc --edition=2024 (debug and -O): exits 42, stderr "err: Broken pipe (os error 32)" (both default and SIGPIPE ignored).
// Tovi (debug and --release): dies with SIGPIPE (exit 141) under default signals; with SIGPIPE ignored, exits 0 with stderr "no err".
// Stdout::write_fmt (crates/tovi_front/src/io.tovi:90,94) calls print! and unconditionally returns Ok(()).
use std::io::{self, Write};
fn main() {
    let mut out = io::stdout();
    for i in 0..50000 {
        if let Err(e) = writeln!(out, "line {i} xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx") {
            eprintln!("err: {e}");
            std::process::exit(42);
        }
    }
    eprintln!("no err");
}
