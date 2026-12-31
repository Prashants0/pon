// rustc: E0624, `N` is private. Tovi ran it: a chain of more than eight aliases.
mod m { pub struct T; impl T { const N: usize = 2; pub const P: usize = 3; } pub const fn _u() -> usize { T::N } }
type A0 = A1; type A1 = A2; type A2 = A3; type A3 = A4; type A4 = A5; type A5 = A6; type A6 = A7; type A7 = A8; type A8 = A9; type A9 = A10; type A10 = A11; type A11 = A12; type A12 = m::T;
fn f(_: [i32; A0::N]) {}
fn main() { f([1, 2]); println!("ok") }
