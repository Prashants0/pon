struct A<T: Copy> {
    v: T,
}
struct B<T> {
    a: A<T>,
}
fn main() {}
