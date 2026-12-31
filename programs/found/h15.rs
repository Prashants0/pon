// a: derived Ord takes the order of declaration, not of the discriminants.
// rustc 1.100.1: prints `false [B, A]`
// Tovi: prints `true [A, B]`
// Place: lower/known.rs `order`: compares the number of the variant.
#[derive(PartialEq, Eq, PartialOrd, Ord, Debug)] enum E { A = 2, B = 1 }
fn main() { let mut v = vec![E::A, E::B]; v.sort(); println!("{} {v:?}", E::A < E::B); }
