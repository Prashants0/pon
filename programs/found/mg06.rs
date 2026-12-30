// Such an array in a struct, moved away in some cases only.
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
struct S {
    a: [W; 40],
    n: i32,
}
fn go(c: bool) {
    let s = S {
        a: std::array::from_fn(|_| W::B(d("y"))),
        n: 3,
    };
    if c {
        let b = s.a;
        println!("moved {}", b.len());
    }
    println!("end {}", s.n);
}
fn main() {
    go(true);
    go(false)
}
