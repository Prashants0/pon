// Wrong accept (use-after-free at runtime in debug and --release): rustc rejects E0276 (`impl has stricter requirements than trait`), Tovi accepts and prints clobbered freed memory ("ZZZZ...").
// Cause: `block.rs::asks_more` (`follows` at line 455) checks `a.0` and `of.args` for `Type::Assoc`, but ignores `of.lives`, so `T: 'static` falsely implies `<T as Other<'x>>::A: 'static` even though `'x` is not `'static`.
// Repro: `tovi check --no-daemon kn02.rs` (succeeds) and `tovi run --no-daemon kn02.rs` (prints `b=ZZZZ...`).
use std::fmt::Display;
trait Other<'x> { type A: Display; fn get(&self, s: &'x str) -> Self::A; }
struct P;
impl<'x> Other<'x> for P { type A = &'x str; fn get(&self, s: &'x str) -> &'x str { s } }
trait Tr { fn f<'x, T: Other<'x>>(&self, x: &'x str, t: T) -> Box<dyn Display> where T: 'static; }
struct S;
impl Tr for S {
    fn f<'x, T: Other<'x>>(&self, x: &'x str, t: T) -> Box<dyn Display>
    where <T as Other<'x>>::A: 'static {
        Box::new(t.get(x))
    }
}
fn main() {
    let b: Box<dyn Display>;
    {
        let s = String::from("boom_freed_string_1234567890");
        b = S.f(&s, P);
    }
    let _clobber = String::from("ZZZZZZZZZZZZZZZZZZZZZZZZZZZZ");
    println!("b={}", b);
}
