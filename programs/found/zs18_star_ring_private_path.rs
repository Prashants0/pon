use crate::b::*;
mod c { pub(crate) use crate::*; }
fn f() { use crate::a::a::*; }
pub mod a { use crate::a::c::*; pub use crate::b::*; use crate::*; }
pub mod b { use crate::b::b::T as T; pub use crate::*; pub(crate) use crate::c::b::T as U; }
pub struct T;
pub mod d { pub use crate::*; }
fn main() {}