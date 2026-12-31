// rustc --edition=2024 (debug and -O): exits 0, prints nothing.
// Tovi (`tovi check` / `tovi build`, debug and --release): exit 2, internal compiler error:
// `panicked at crates/tovi_front/src/check/choice.rs:47:47: index out of bounds: the len is 0 but the index is 1`.
// Place: crates/tovi_front/src/check/choice.rs:47 (`first_part` indexes `tt.variants_of(s)[way]` without checking `variants_of(s)` is non-empty after error recovery from `Option::<String>::None`).
use std::cell::RefCell;
fn main() {
    let c = RefCell::new(Option::<String>::None);
    let Some(s) = c.borrow().as_ref().cloned() else {
        *c.borrow_mut() = Some(String::from("set"));
        return;
    };
    println!("got {s}");
}
