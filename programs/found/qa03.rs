// WRONG RESULT (silent). A macro of a #[cfg(test)] module replaces the real one in a normal build. rustc prints "2", Tovi "1".
// Without the first line rustc refuses ("cannot find macro `a`"), Tovi prints 1; the same for #[macro_export] and crate::a!().
// A definition Tovi cannot read in such a module (an unknown fragment) also refuses the whole program.
// Place: macros.rs Expander::scope walks modules that #[cfg(test)] leaves out.
macro_rules! a { () => { 2 } }
#[cfg(test)] #[macro_use] mod t { macro_rules! a { () => { 1 } } }
fn main() { println!("{}", a!()); }
