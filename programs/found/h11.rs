// a: `==` of two arrays compares bits where PartialEq is hand-written (vec == vec is right).
// rustc 1.100.1: prints `true true`
// Tovi: prints `true false`
// Place: types.rs `custom_in`: `d.elem >= STRUCT` is asked before `settle`, so an element type that was inferred counts as plain; with `let a: [C; 1]` it is right.
struct C(i32);
impl PartialEq for C { fn eq(&self, _: &C) -> bool { true } }
fn main() { println!("{} {}", vec![C(1)] == vec![C(2)], [C(1)] == [C(2)]); }
