// ACCEPTED, rustc refuses (E0308): an expr argument that is a block, `if` or `match`, first in a statement of the macro, ends that
// statement in rustc. Tovi prints "4".
macro_rules! m { ($a:expr) => {{ let y = 1; $a - y }} }
fn main() { println!("{}", m!(if true { 5 } else { 6 })); }
