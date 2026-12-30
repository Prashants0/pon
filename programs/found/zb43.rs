use std::fmt::{self, Write};
struct W;
impl Write for W {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if s == ": " { Err(fmt::Error) } else { Ok(()) }
    }
}
struct A;
impl fmt::Debug for A {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("A").field("n", &1).finish()
    }
}
fn main() {
    let r = write!(W, "{:#?}", A);
    println!("{r:?}");
}
