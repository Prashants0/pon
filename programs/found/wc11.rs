use std::convert::Infallible;
enum E { V, W(Infallible), X { a: u8, b: (u8, Infallible) } }
struct S(Infallible, u8);
enum F { A(u8), B(S), C([Infallible; 2]) }
#[derive(Clone, Copy)] enum G { A(u8), B([Infallible; 0]) }
use E::V;
fn r(x: Result<u8, Infallible>) -> u8 { let Ok(n) = x; n }
fn o(x: Option<Infallible>) -> u8 { match x { None => 3 } }
fn n(x: Option<Infallible>) { let None = x; }
fn main() {
    let V = V;
    match E::V { V => println!("v") }
    match F::A(4) { F::A(n) => println!("{n}") }
    let F::A(m) = F::A(5);
    match G::A(1) { G::A(n) => println!("{n}"), G::B(_) => println!("b") }
    n(None);
    println!("{} {} {m}", r(Ok(2)), o(None));
}
