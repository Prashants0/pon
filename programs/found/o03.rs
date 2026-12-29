// Compiler crash, also with --no-daemon and before this piece: the number of an enum as a const argument.
const A: usize = Q::Z as usize;
enum Q { Y, Z }
struct S<const K: usize> { v: [u8; K] }
fn mk() -> S<A> { S { v: [0; A] } }
fn main() { println!("{}", mk().v.len()); }
