// WRONG RESULT (silent), in tovi36 (tovi33 refuses). #[cfg(test)] before a macro call removes only the first item that the call makes.
// rustc prints "x", Tovi "x" and "drop".
// Also: with `fn a() ..` and `fn b() ..` in the macro, b() can be called (rustc: E0425). A macro that makes one item is right.
// Before a definition the attribute does nothing: `#[cfg(test)] macro_rules! a { () => { 1 } }` hides an `a` before it (2 in rustc, 1 in Tovi).
// Place: the text of an expansion is put behind the attribute; the attribute belongs to the whole call.
struct D;
trait T { fn t(&self) -> i32 { 1 } }
macro_rules! f { () => { impl T for D {} impl Drop for D { fn drop(&mut self) { println!("drop"); } } } }
#[cfg(test)] f!();
fn main() { let _d = D; println!("x"); }
