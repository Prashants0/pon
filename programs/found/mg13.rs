// Such enums while a panic goes through.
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
    let r = std::panic::catch_unwind(|| {
        let a = W::A(d("1"));
        let b = [W::B(d("2")), W::A(d("3"))];
        let c = b;
        if c.len() == 2 {
            panic!("p")
        }
        drop(a);
    });
    println!("{}", r.is_err());
}
