// ACCEPTED, rustc refuses (expected identifier, found reserved keyword `gen`): a keyword as a macro's name. Tovi prints "1". Also try, async.
// Other small ones: #[macro_use(a)] on a mod, and `0x` as a token of a pattern.
macro_rules! gen { () => { 1 } }
fn main() { println!("{}", gen!()); }
