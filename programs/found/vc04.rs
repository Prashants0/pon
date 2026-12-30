// A drop on the way of a panic, a return or a break looks at what it has (rustc refuses all but vc02).
struct R<'a>(&'a String);
impl Drop for R<'_> {
    fn drop(&mut self) {
        println!("r{}", self.0);
    }
}
fn t() {
    let s = String::from("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    for g in vec![R(&s), R(&s)] {
        drop(g);
        drop(s);
        return;
    }
}
fn main() {
    t();
}
