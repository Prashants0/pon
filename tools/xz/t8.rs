// xz08 (light): a panic in a `Debug` or `Display` while the message of a panic is being written. Rust stops the
// process ("thread panicked while processing panic. aborting.", exit by SIGABRT, 134); nothing more runs.
// Pon (a90b3d15c, both modes) goes on with the second panic as if there were only that: prints `caught`, exit 0.
// Place: the text of a panic is made before the panic begins, so `panic_with` does not see it. Repair: while the text of a
// panic message is made, a panic must abort (a flag of the thread set around it), also for assert_eq! and unwrap.
use std::fmt;
struct Bad;
impl fmt::Debug for Bad { fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result { panic!("in Debug") } }
fn main() {
    println!("start");
    let _ = std::panic::catch_unwind(|| { assert_eq!(1, 2, "{:?}", Bad); });
    println!("caught");
}
