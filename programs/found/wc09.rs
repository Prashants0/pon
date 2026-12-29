use std::convert::Infallible;
enum E { V, W(Infallible) }
fn main() { let t = (&E::V, 1); match t { (E::V, _) => println!("n") } }
