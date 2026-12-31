// LOW (wrong accept, new lint incomplete): a constant that is a variant of an enum has no known value; rustc: this arithmetic operation will overflow. crates/tovi_front/src/certain.rs, Known::find (K::Cast only takes K::Variant)
#[derive(Clone, Copy)]
enum E { A = 30, B }
const K: E = E::B;
fn f() -> i32 { 1 << (K as i32 + 1) }
fn main() { println!("m"); }
