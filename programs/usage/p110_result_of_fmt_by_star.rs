use std::fmt::*; struct A(i32); impl Display for A { fn fmt(&self, f: &mut Formatter<'_>) -> Result { write!(f, "{}", self.0) } } fn main() { println!("{}", A(1)); }
