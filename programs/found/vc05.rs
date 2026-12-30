// A drop on the way of a panic, a return or a break looks at what it has (rustc refuses all but vc02).
struct R<'a>(&'a String);
impl Drop for R<'_> {
    fn drop(&mut self) {
        println!("r{}", self.0);
    }
}
fn f(_a: R, _n: usize) {}
fn t(n: usize) {
    let s = String::from("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    f(R(&s), {
        if n > 0 {
            drop(s);
            return;
        }
        1
    });
}
fn main() {
    t(1);
}
