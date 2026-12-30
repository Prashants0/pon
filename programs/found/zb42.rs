use std::fmt::{self, Write};
struct W;
impl Write for W {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if s.contains('\n') { Err(fmt::Error) } else { Ok(()) }
    }
}
struct E;
impl fmt::Debug for E {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        println!("called");
        f.write_str("x")
    }
}
struct A;
impl fmt::Debug for A {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entry(&E).finish()
    }
}
fn main() {
    let r = write!(W, "{:#?}", A);
    println!("{r:?}");
}
