// Fault (Low, older): `tovi run` closes the descriptors above 2 that the caller hands on, also with --no-daemon. So a
// file name made by the shell's <(..) cannot be read, and `5<file` does not reach the program or its children.
// Place: crates/tovi_link/src/image.rs, `run_child` (close_from)
// How to see it, in zsh or bash: tovi run yc02.rs -- <(echo sub)     (the same with --no-daemon)
// expected (rustc, and the built file): Ok("sub\n")      got: Err("Bad file descriptor (os error 9)") or similar
fn main() {
    for a in std::env::args().skip(1) {
        println!("{:?}", std::fs::read_to_string(&a).map_err(|e| e.to_string()));
    }
}
