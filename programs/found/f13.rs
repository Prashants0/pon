// ACCEPTED, rustc refuses: an expr or literal fragment where only a pattern or a field number may stand, and `$t::MAX`
// with $t:ty. Tovi prints "1 1 255". (m!(x) BINDS a new x: a match that always hits.)
macro_rules! m { ($e:expr) => { match 5 { $e => 1, _ => 0 } } }
macro_rules! t { ($t:expr, $i:literal) => { $t.$i } }
macro_rules! k { ($t:ty) => { $t::MAX } }
fn main() { println!("{} {} {}", m!(x), t!((1, 2), 0), k!(u8)); }
