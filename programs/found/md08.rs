// rustc --edition=2024: error[E0599]: no method named `x` found for struct `S` in the current scope.
// Tovi before step 1 of the files: accepted.
pub struct S; mod x { pub trait Q { fn x(&self) {} } impl Q for super::S {} } mod y { pub trait Q { fn y(&self) {} } impl Q for super::S {} } fn main() { use x::*; #[allow(dead_code)] trait Q {} S.x() }
