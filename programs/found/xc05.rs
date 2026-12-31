// Fault (Medium, new in ae306dd6): speed. `write!(f, ..)` in an implementation of Display or Debug no longer goes to
// the text at once, but makes a Vec of pieces, each with a String of its own.
// Place: crates/tovi_front/src/lower/text.rs, `write_at_once` (the case of the Formatter was taken out), fmt_push and
// fmt_render in std.tovi
// How to see it: tovi build --release xc05.rs -o p && ./p, with the same output (12728000)
// instructions, cycles in millions: rustc -O 680, 110; tovi 1436bf0d 213, 25; tovi ae306dd6 1391, 257
// (writeln! to the locked stdout and println!, 400000 lines, and 500000 write! to a Vec: 1876 to 2612 instructions)
// Way out: a Formatter without the new flag 256 writes into a String that cannot fail: take the old way there.
use std::fmt::{self, Write};
struct V { x: i32, y: i32 }
impl fmt::Display for V {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "({}, {})", self.x, self.y) }
}
struct L(Vec<V>);
impl fmt::Display for L {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (i, v) in self.0.iter().enumerate() {
            if i > 0 { write!(f, ", ")?; }
            write!(f, "{}", v)?;
        }
        Ok(())
    }
}
fn main() {
    let l = L((0..1000).map(|i| V { x: i, y: i * 7 }).collect());
    let mut n = 0;
    for _ in 0..500 {
        n += l.to_string().len();
        let mut s = String::new();
        write!(s, "{l}").unwrap();
        n += s.len();
    }
    println!("{n}");
}
