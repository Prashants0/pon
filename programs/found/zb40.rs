use std::fmt;
struct E;
impl fmt::Debug for E {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("x")?;
        Err(fmt::Error)
    }
}
fn main() {
    panic!("{:#?}", [E]);
}
