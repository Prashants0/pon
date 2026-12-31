// ACCEPTED, rustc refuses (E0659, `m` is ambiguous): a macro made by another macro hides one that was in scope. Tovi prints "2".
// The same inside a function. Repaired in tovi36 (refused there).
macro_rules! mk { () => { macro_rules! m { () => { 2 } } } }
macro_rules! m { () => { 1 } }
mk!();
fn main() { println!("{}", m!()); }
