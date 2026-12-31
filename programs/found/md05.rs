// rustc --edition=2024: error[E0659]: `a` is ambiguous.
// Tovi before step 1 of the files: accepted.
mod a { pub fn f() {} pub mod a { pub fn f() {} } } fn main() { use a::*; f(); }
