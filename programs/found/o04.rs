// Refused, also before this piece: `impl` of a trait that the compiler knows, for a type alias.
struct X(i32);
type T = X;
impl std::fmt::Display for T { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "T{}", self.0) } }
fn main() { println!("{}", X(1)); }
