struct A<T: Copy> {
    v: T,
}
fn f<T>(v: T) -> A<T> {
    A { v }
}
fn main() {}
