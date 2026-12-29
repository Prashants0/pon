struct A<F: FnMut()> {
    f: F,
}
fn main() {
    let x = String::new();
    let a = A { f: || drop(x) };
}
