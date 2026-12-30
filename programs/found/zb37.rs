use std::fmt::{self, Debug, Formatter};
struct A;
impl Debug for A {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_map().value(&1).finish()
    }
}

fn main() {
    println!("p{:#?}q", A);
}
