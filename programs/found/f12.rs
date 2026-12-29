// ACCEPTED, rustc refuses: a trailing `;` in a macro used as an expression (error by default), here as a closure body.
// Pon prints "1". Same family: `{ m!() }` with body `1;` (Pon gives ()), and `m!()` with body `let a = 1; a`.
macro_rules! m { () => { 1; } }
fn main() { let f = || m!(); println!("{}", f()); }
