// Fault (Medium): started with descriptor 0, 1 or 2 closed, a Tovi program gives these numbers to its own files and
// pipes: what println! writes lands in the user's file. Rust opens /dev/null for the closed ones before main.
// The same swaps stdout and stderr of a child when both are given as File, and the child of `output()` lacks stdin.
// Place: crates/tovi_codegen/src/runtime.rs:66 (`start`); older than Command. Rust: poll on 0..2, open /dev/null if
// POLLNVAL.
// How to see it: tovi build yb06.rs -o p && ./p >&-     (debug and --release)
// expected (rustc): "data\n"      got: "message for the user\ndata\n"
use std::io::Write;
fn main() {
    let mut f = std::fs::File::create("yb06.txt").unwrap();
    println!("message for the user");
    f.write_all(b"data\n").unwrap();
    drop(f);
    eprintln!("{:?}", std::fs::read_to_string("yb06.txt").unwrap());
    std::fs::remove_file("yb06.txt").unwrap();
}
