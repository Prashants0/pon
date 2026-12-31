// Wrong accept (use-after-free at runtime in debug and --release): rustc rejects E0276 (`impl has stricter requirements than trait`), Tovi accepts and prints clobbered freed memory ("WWWW...").
// Cause: `block.rs::asks_more` (`follows` at line 455) checks only `a.0` when `a.1` is `None` (`Self::A: 'static`), ignoring the trait's own lifetime parameter `'x` in `impl<'x> Tr<'x> for S`, so `parts(S)` is empty and `Self::A: 'static` is accepted despite `type A = &'x str`.
// Repro: `tovi check --no-daemon kn03.rs` (succeeds) and `tovi run --no-daemon kn03.rs` (prints `b=WWWW...`).
use std::fmt::Display;
trait Tr<'x> {
    type A: Display;
    fn f<T>(&self, x: &'x str, t: T) -> Box<dyn Display> where T: 'static;
}
struct S;
impl<'x> Tr<'x> for S {
    type A = &'x str;
    fn f<T>(&self, x: &'x str, _t: T) -> Box<dyn Display> where Self::A: 'static {
        let a: Self::A = x;
        Box::new(a)
    }
}
fn main() {
    let b: Box<dyn Display>;
    {
        let s = String::from("boom_freed_string_1234567890");
        b = S.f(&s, 1);
    }
    let _clobber = String::from("WWWWWWWWWWWWWWWWWWWWWWWWWWWW");
    println!("b={}", b);
}
