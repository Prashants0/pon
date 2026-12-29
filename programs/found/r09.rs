struct A<T: Copy> {
    v: T,
}
fn f(x: A<String>) {}
fn main() {}
