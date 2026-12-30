mod t { pub fn g() -> i32 { 4 } } mod c { pub mod t {} } fn main() { println!("{}", { use crate::t; use crate::c::*; use t::g; g() }); }
