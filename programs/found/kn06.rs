// Wrong refuse of valid Rust: rustc accepts and prints `ok`, Tovi rejects `wrong-signature` (`f asks for T: 'static here, which does not follow from what the trait says`).
// Cause: `block.rs::asks_more` does not learn implied lifetime bounds (such as `T: 'static`) from supertraits of bounds in `h.bounds` (`T: Ever` where `trait Ever: 'static`).
// Repro: `tovi check --no-daemon kn06.rs` vs `rustc --edition 2024 kn06.rs`.
trait Ever: 'static {}
trait Tr { fn f<'a, T: Ever>(&self, x: &'a str, t: T) where 'a: 'a; }
struct S;
impl Ever for i32 {}
impl Tr for S { fn f<'a, T: Ever>(&self, _x: &'a str, _t: T) where 'a: 'a, T: 'static {} }
fn main() { S.f("a", 1); println!("ok"); }
