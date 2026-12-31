// ACCEPTED, rustc refuses (macro expansion ignores `{` and any tokens following): a path fragment before `{`. Tovi prints "1".
// Also accepted: $p { a: 1 } with $p:ty, $p::new() with $p:path, $p!() with $p:path.
macro_rules! u { ($p:path) => { $p { a: 1 } } }
struct S { a: i32 }
fn main() { println!("{}", u!(S).a); }
