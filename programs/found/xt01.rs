// BLOCKING in 135b11480, repaired in 918d6f433 | crates/tovi_front/src/io.tovi: StdinLock, StdoutLock, StderrLock
// `impl Drop` for a type without size: every function that takes a lock, a struct or a list with one, BufWriter::new(stdout().lock()) ends with "internal compiler error" (gen.rs:649, tovi_opt build.rs:467). New through the repair of xs26. General rest: a library type without size must not get an `impl Drop`; a check in the tests of the library would find it.
// rustc: x
// Tovi 135b11480: | error[internal-error]: internal compiler error: panicked at crates/tovi_codegen/src/gen.rs:649:31:
use std::io::Write;
fn f(mut o: std::io::StdoutLock) { writeln!(o, "x").unwrap(); }
fn main() { f(std::io::stdout().lock()); }
