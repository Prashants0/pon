// Compiler panic (ICE): rustc accepts, Tovi panics at `crates/tovi_front/src/types.rs:83:31` (`index out of bounds: the len is 17 but the index is 3221225474`, a `STRUCT` `Tv` passed to `machine`).
// Same for named generic structs (`W { x: s.as_str() }`) and generic enums (`E::A(s.as_str())`) discarded with `let _ = ...`.
// Repro: `tovi check --no-daemon kn04.rs` (exits 2 with internal compiler error).
struct W<T>(T);
fn main() {
    let s = String::from("hi");
    let _ = W(s.as_str());
}
