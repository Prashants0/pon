struct A<F: Fn()> {
    f: F,
}
fn main() {
    let mut x = 0;
    let f = || x += 1;
    let a = A { f };
}
