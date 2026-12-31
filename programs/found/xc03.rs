// Fault (High, older: also in target-main, tovi40..tovi48): valid Rust refused, with a wrong reason. A borrow of a local
// variable of a loop's body cannot be passed as `&dyn Trait` (nor `&mut dyn Trait`): "does not live long enough".
// With `&i32` instead of `&dyn Display`, or outside of a loop, it is accepted. Ordinary programs meet this.
// Place: the lifetime that is put for `dyn Trait` in a parameter; probably the same variable for every round of the loop
// How to see it: tovi check xc03.rs
// expected (rustc): accepted, prints 0 and 1
// got: error[borrowed-too-short]: `p` does not live long enough: it goes away at the end of the block it is declared in
use std::fmt::Display;
fn show(d: &dyn Display) { println!("{d}"); }
fn main() {
    for i in 0..2 {
        let p = i;
        show(&p);
    }
}
