// Run with closed stdin: ./prog <&-
// rustc --edition=2024 (debug and -O): exits 0, prints "true".
// Tovi (debug and --release): exits 0, prints "false" (EBADF from fgetln in crates/tovi_front/src/io.tovi:27; Rust sanitizes closed fds to /dev/null).
use std::io;
fn main() {
    let mut s = String::new();
    println!("{}", io::stdin().read_line(&mut s).is_ok());
}
