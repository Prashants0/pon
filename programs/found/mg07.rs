// An enum with one variant has no number at all.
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
#[derive(Debug)]
enum X {
    A(D),
}
fn go(c: bool) {
    let x = X::A(d("1"));
    if c {
        let y = x;
        println!("{y:?}")
    }
    println!("end")
}
fn main() {
    go(true);
    go(false);
    let X::A(z) = X::A(d("2"));
    println!("{z:?}");
}
