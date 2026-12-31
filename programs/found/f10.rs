// VALID PROGRAM REFUSED, unclear message. `let` in a macro renames x everywhere in the expansion: also in its own
// initialiser, as a field name and as a function name. Tovi: "there is no variable `(renamed x)`" (and for the lines
// below: "`P` has no field `(renamed name)`", "no function `(renamed name)`"). rustc prints "6 3 10".
struct P { x: i32 }
fn total(a: i32) -> i32 { a * 2 }
macro_rules! a { ($e:expr) => {{ let x = $e; let x = x + 1; x }} }
macro_rules! b { ($e:expr) => {{ let x = $e; let p = P { x: x + 1 }; p.x }} }
macro_rules! c { ($e:expr) => {{ let total = total($e); total }} }
fn main() { println!("{} {} {}", a!(5), b!(2), c!(5)); }
