use std::fmt::{self, Debug, Formatter};
struct A;
impl Debug for A {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_map().key(&1);
        f.write_str("end\nline")
    }
}

fn main() {
    println!("p{:#?}q", A);
}
