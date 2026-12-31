// Both debug and release: rustc prints "ok 1", Tovi refuses with error[unsupported] ("the lifetimes in these types are too involved"); REGRESSION: tovi55 accepts and prints "ok 1".
type StaticFirst<T> = (&'static str, T);
fn main() {
    let x: StaticFirst<_> = ("ok", 1);
    println!("{} {}", x.0, x.1);
}
