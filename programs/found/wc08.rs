use std::convert::Infallible;
enum E { V, W(Infallible) }
struct P { e: E }
fn f(p: &P) { match p.e { E::V => println!("n") } }
fn main() { f(&P { e: E::V }); }
