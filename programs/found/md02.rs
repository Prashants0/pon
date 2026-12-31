// rustc --edition=2024: error[E0364]: `q` is only public within the crate, and cannot be re-exported outside.
// Tovi before step 1 of the files: accepted.
mod c { pub fn q() {} } mod f { pub(crate) use crate::c::q; pub use self::q as r; } fn main() {}
