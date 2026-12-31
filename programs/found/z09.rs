// rustc --edition=2024 (debug and -O): exits 0, prints "1".
// Tovi: compile error[wrong-count]: `None` takes one type / `Ok` takes two types.
// crates/tovi_front/src/parse.rs:1456-1461 hardcodes turbofish arity for None/Some (1) and Ok/Err (2) even when shadowed by `use E::*`.
enum E<A, B> { None, Ok(A), Err(B) }
use E::*;
fn main() {
    let a = None::<i32, bool>;
    let b = Ok::<i32, bool>(1);
    if let (None, Ok(x)) = (a, b) { println!("{x}"); }
}
