// An enum whose variants all own something, without a number that is free, is moved away.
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
enum W {
    A(D),
    B(D),
}
fn main() {
    let w = W::A(d("1"));
    let v = w;
    println!("{v:?}");
    let u = W::B(d("2"));
    drop(u);
    println!("end");
}
