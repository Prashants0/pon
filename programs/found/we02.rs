// Fault (Medium, wrong accept, NEW with tovi-boxes2; 4126ab8c refused it): behind a `Box` rustc wants every pattern, as behind a reference.
// Place: crates/tovi_front/src/check/cover.rs has_value: `*b` of a `Box` is K::Field with BOXED, not K::Deref.
// Cure: K::Field with `n.b == BOXED` gives false; then `h.f` through a `Box` is right too.
// rustc: error[E0005] twice.  Tovi: accepted, prints "1 1".
use std::convert::Infallible;
struct H { f: Result<u8, Infallible> }
fn main() {
    let b = Box::new(Ok::<u8, Infallible>(1)); let Ok(n) = *b;
    let h = Box::new(H { f: Ok(1) }); let Ok(m) = h.f;
    println!("{n} {m}");
}
