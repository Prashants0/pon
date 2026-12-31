// Fault (Low): std::process::abort writes out what print! has left in the buffer of stdout; in Rust it is lost.
// Place: abort goes to the abort of libc, which writes out the C streams on the Mac; stdout of Tovi is such a stream.
// How to see it: tovi build yc03.rs -o p && ./p | cat      (debug and --release)
// expected (rustc): "line\n", signal 6       got: "line\nlost?", signal 6
fn main() {
    println!("line");
    print!("lost?");
    std::process::abort();
}
