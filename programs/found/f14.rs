// ACCEPTED, rustc refuses (hard error in arm 1, no second arm): a fragment that begins well and then breaks.
// Tovi prints "2 2 2".
macro_rules! t { ($x:ty) => { 1 }; ($($t:tt)*) => { 2 } }
macro_rules! p { ($x:pat) => { 1 }; ($($t:tt)*) => { 2 } }
macro_rules! l { ($x:literal) => { 1 }; ($($t:tt)*) => { 2 } }
fn main() { println!("{} {} {}", t!((1, 2)), p!(-x), l!(-x)); }
