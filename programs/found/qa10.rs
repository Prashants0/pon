// ACCEPTED, rustc refuses (macro expansion ends with an incomplete expression): `let` without `;` at the end of a macro. Tovi prints "1".
// Easy to write: also { let $x = 1 } and { $(let $x = 1);* }.
macro_rules! m { ($x:ident) => { let $x = 1 } }
fn main() { m!(q); println!("{q}"); }
