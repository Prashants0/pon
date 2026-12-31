// Fault (Low, ae306dd6; before it the difference was larger): the pieces in which `write!` reaches a writer. Rust puts
// literals among the arguments into the text while it compiles ("x{}!y{}", 1, 2 is one piece, "x1!y2"), and writes a
// negative or a decimal number in several pieces. It shows when a writer refuses a piece, or counts them.
// Place: crates/tovi_front/src/lower/text.rs, `write_pieces`
// How to see it: tovi build xc08.rs -o p && ./p     (debug and --release)
// expected (rustc): Err(Error) ""      got: Err(Error) "x1"
use std::fmt::{self, Write};
struct Picky(String);
impl Write for Picky {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if s.contains('!') { return Err(fmt::Error); }
        self.0.push_str(s);
        Ok(())
    }
}
fn main() {
    let mut p = Picky(String::new());
    let r = write!(p, "x{}!y{}", 1, 2);
    println!("{r:?} {:?}", p.0);
}
