// So has a `Result` whose error cannot be.
#[derive(Debug)]
struct D(String);
impl Drop for D {
    fn drop(&mut self) {
        println!("d{}", self.0)
    }
}
fn d(s: &str) -> D {
    D(s.into())
}
use std::convert::Infallible;
fn mk() -> Result<D, Infallible> {
    Ok(d("1"))
}
fn go(c: bool) {
    let x = mk();
    if c {
        let y = x;
        println!("{y:?}")
    }
    println!("end")
}
fn main() {
    go(true);
    go(false);
    let v = vec![mk(), mk()];
    for x in v {
        println!("{x:?}")
    }
}
