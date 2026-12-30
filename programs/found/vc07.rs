// A drop on the way of a panic, a return or a break looks at what it has (rustc refuses all but vc02).
struct R<'a>(&'a String);
impl Drop for R<'_> {
    fn drop(&mut self) {
        println!("r{}", self.0);
    }
}
fn h(n: i32) {
    if n > 3 {
        panic!("h")
    }
}
fn main() {
    let s = String::from("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    let _g = R(&s);
    drop(s);
    let mut i = 0;
    loop {
        i += 1;
        h(i);
    }
}
