// Fault (Low): `{:#?}` prints SystemTime, Instant, ExitCode, ExitStatus, Output and Command on one line; Rust uses its
// form with one field per line (and for Command a struct with `program` and `args`). Also inside a user's struct with
// #[derive(Debug)]. Likewise a width goes to the numbers inside in Rust: `{:>30?}` of an ExitCode.
// Place: crates/tovi_front/src/time.tovi and process.tovi, the `impl Debug` that use `write!` instead of debug_struct /
// debug_tuple
// How to see it: tovi build yb09.rs -o p && ./p     (debug and --release); compare with rustc
// expected (rustc): 21 lines, the first `SystemTime {`      got: 4 lines
use std::process::{Command, ExitCode, ExitStatus};
fn main() {
    println!("{:#?}", std::time::UNIX_EPOCH);
    println!("{:#?}", ExitCode::from(3));
    println!("{:#?}", ExitStatus::default());
    println!("{:#?}", Command::new("echo").arg("hi"));
}
