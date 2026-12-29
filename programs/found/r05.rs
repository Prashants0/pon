struct A<F: Fn()> {
    f: F,
}
fn main() {
    let mut x = 0;
    let a = A { f: || x += 1 };
}
