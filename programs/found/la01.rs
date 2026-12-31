// rustc: E0624, `N` is private. Tovi ran it and printed 2: `Self` in an array length outside of the module of the type.
mod m { pub struct T; impl T { const N: usize = 2; } }
impl m::T { fn f() -> [i32; Self::N] { [1; 2] } }
fn main() { println!("{}", m::T::f().len()) }
