// WRONG RESULT (silent): wrong arm. Where Tovi's parser cannot read a fragment, the next arm is tried; rustc takes arm 1.
// rustc prints "1 1 1 1 1", Tovi "2 2 2 2 2". (Kinds: ty, path, pat, expr; more in the report.)
// Place: macros.rs, consume/fragment: Ok(None) for everything but an expr with a few first tokens.
macro_rules! t { ($x:ty) => { 1 }; ($($t:tt)*) => { 2 } }
macro_rules! p { ($x:path) => { 1 }; ($($t:tt)*) => { 2 } }
macro_rules! q { ($x:pat) => { 1 }; ($($t:tt)*) => { 2 } }
macro_rules! e { ($x:expr) => { 1 }; ($($t:tt)*) => { 2 } }
enum E { A }
impl E { fn t() -> i32 { t!(Self) } fn p() -> i32 { p!(Self::A) } }
fn main() { let _ = E::A; println!("{} {} {} {} {}", E::t(), E::p(), q!(::std::f64::consts::PI), e!(_), e!(::std::mem::size_of::<i32>())); }
