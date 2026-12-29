struct A<T: Copy> {
    v: T,
}
fn main() {
    let a = A { v: String::new() };
}
