// ACCEPTED, rustc refuses (there is no argument named `x`): {x} in a format string made by concat! or stringify!. Tovi prints "a1".
// Also through a macro: ($f:literal) => { println!(concat!("> ", $f)) } with "{x}", an ordinary logging macro.
fn main() { let x = 1; println!(concat!("a", "{x}")); }
