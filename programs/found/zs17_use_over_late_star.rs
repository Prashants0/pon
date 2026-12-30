pub struct T(pub i32); pub mod c { pub use crate::*; } fn main() {} pub mod g { use crate::a::*; use c::T as U; } pub mod a { pub use crate::a::c::*; use crate::*; }
