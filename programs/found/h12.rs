// a: unwrap_or_default gives zeros, not the Default of the type.
// rustc 1.100.1: prints `B C(7) A`
// Tovi: prints `A C(0) A`
// Place: lower/holder.rs method::UNWRAP_OR_DEFAULT stores 0 in all scalars; `default_value` in lower/known.rs is right.
#[derive(Debug, Default)] enum E { A, #[default] B }
#[derive(Debug)] struct C(i32);
impl Default for C { fn default() -> C { C(7) } }
fn main() { println!("{:?} {:?} {:?}", None::<E>.unwrap_or_default(), None::<C>.unwrap_or_default(), E::A); }
