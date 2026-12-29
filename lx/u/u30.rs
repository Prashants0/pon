use std::convert::Infallible;
enum E { V(i32), W(Infallible) } fn main() { let e = E::V(3); let r = &e; let E::V(n) = *r; println!("{n}"); }
