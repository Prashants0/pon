// ACCEPTED, rustc refuses (expected one of .. found `m`): a call with ( ) in the middle of a block without `;`, when the body ends in `}`.
// Tovi prints "tt". Also `m!() 5` with body `{}`, `while ..{}`, `for ..{}` or `fn q() {}`.
macro_rules! m { () => { if true { print!("t") } } }
fn main() { m!() m!(); println!(); }
