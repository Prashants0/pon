// rustc --edition=2024: error[E0423]: cannot initialize a tuple struct which contains private fields.
// Tovi before step 1 of the files: accepted.
mod a { pub struct T(i32); pub fn f() -> i32 { super::T(4).0 } } pub use a::T; fn main() { println!("{}", a::f()); }
