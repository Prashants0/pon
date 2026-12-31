// Tovi accepts this. Right (rustc 2024): E0283 "type annotations needed: cannot satisfy `impl Sized: Send`", because
// the function asks about its own hidden type while that is being found.
// Harmless: the answer that Tovi gives is right for the type (with an `Rc` as the result it refuses).
fn send<T: Send>(_: T) {}
fn a(n: i32) -> impl Sized {
    if n == 0 { return 1; }
    send(a(n - 1));
    1
}
fn main() { a(3); }
