// MEDIUM (valid Rust refused): Flow::signature_of only inspects direct frame.bounds for Fn*,
// missing supertrait Fn bounds (`trait MyFn: Fn(&str) -> &str`).
// rustc --edition 2024 accepts and prints "5". tovi36 refuses with error[wrong-lifetime].
trait MyFn: Fn(&str) -> &str {}
impl<F: Fn(&str) -> &str> MyFn for F {}
fn call<F: MyFn>(f: F) -> usize {
    let s = String::from("hello");
    f(&s).len()
}
fn main() { println!("{}", call(|s: &str| s)); }
