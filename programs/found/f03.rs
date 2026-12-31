// WRONG RESULT (silent). A caller local made by another macro (with an ident argument) is not known as a caller name.
// rustc prints "11", Tovi "20".
macro_rules! keep { ($n:ident, $v:expr) => { let $n = $v; } }
macro_rules! add { ($e:expr) => { match 10 { x => $e + x } } }
fn main() { keep!(x, 1); println!("{}", add!(x)); }
