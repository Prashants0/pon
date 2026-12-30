// A drop on the way of a panic, a return or a break looks at what it has (rustc refuses all but vc02).
struct R<'a>(&'a String);
impl Drop for R<'_> {
    fn drop(&mut self) {
        println!("r{}", self.0);
    }
}
fn t(n: usize) {
    let s = String::from("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    let _g = R(&s);
    if n > 0 {
        drop(s);
        panic!("p");
    }
}
fn main() {
    t(1);
}
