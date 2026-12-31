// Kind: wrong accept
// Severity: high (accepts contradictory associated types from two supertraits)
// rustc --edition 2024: refuses with `error[E0284]: type annotations needed: cannot satisfy
// \`<T as Iterator>::Item == i32\``.
// tovi55: accepts without error.
// Source: crates/tovi_front/src/traits.rs (`promise`/`give`: contradictory `Item` constraints coming
// from two separate bounds `A + B` on `T` are not checked against each other in `promise`).
trait A: Iterator<Item = i32> {}
trait B: Iterator<Item = u8> {}
fn f<T: A + B>(_t: T) {}
fn main() {}
