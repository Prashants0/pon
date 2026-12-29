struct A<T: Copy> {
    v: T,
}
fn f<T>(x: A<T>) {}
fn main() {}
