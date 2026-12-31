// rustc --edition=2024: error[E0365]: `Q` is private, and cannot be re-exported.
// Tovi before step 1 of the files: accepted.
mod c { pub trait Q { fn q(&self) {} } } mod f { use crate::c::*; pub(crate) use self::Q; } fn main() {}
