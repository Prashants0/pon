// An enum with a `drop` of its own, moved away in some cases.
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
impl Drop for W2 {
    fn drop(&mut self) {
        println!("w2")
    }
}
enum W2 {
    A(D),
    B(D),
    C,
}
fn go(c: bool, i: i32) {
    let x = match i {
        0 => W2::A(d("1")),
        1 => W2::B(d("2")),
        _ => W2::C,
    };
    if c {
        let y = Some(x);
        println!("{}", y.is_some())
    }
    println!("end")
}
fn main() {
    for i in 0..3 {
        go(true, i);
        go(false, i)
    }
    println!("{}", matches!(W2::C, W2::C));
    if let W2::A(d) = &W2::A(d("5")) {
        println!("{d:?}")
    }
}
