use std::fmt;
struct E;
impl fmt::Debug for E {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("x")?;
        Err(fmt::Error)
    }
}
struct A;
impl fmt::Debug for A {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let _ = f.debug_list().entry(&E).finish();
        f.write_str("end")
    }
}
fn main() {
    println!("{}", format!("{:#?}", A));
}
