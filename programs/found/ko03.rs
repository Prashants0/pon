// Wrong accept (use-after-free in debug & --release): rustc refuses E0276 (`impl has stricter requirements than trait`), tovi2d accepts and prints clobbered freed memory (`b=EEEE...`).
// Cause: flow/generic.rs:444-451 (`projection()` only substitutes trait lifetimes when `trait_of(n.of, n.env) == is.of`, missing supertraits like `Base<'a>` of `Sub<'a>`, so `Self::Out` gets an unconstrained fresh region and `Self::Out: 'static` passes).
use std::fmt::Display;

trait Base<'a> {
    type Out: 'a + Display;
}
trait Sub<'a>: Base<'a> {
    fn f(&self, x: Self::Out) -> Box<dyn Display>;
}
struct S;
impl<'a> Base<'a> for S {
    type Out = &'a str;
}
impl<'a> Sub<'a> for S {
    fn f(&self, x: Self::Out) -> Box<dyn Display>
    where
        Self::Out: 'static,
    {
        Box::new(x)
    }
}
fn main() {
    let b: Box<dyn Display>;
    {
        let s = String::from("boom_freed_string_1234567890");
        b = S.f(&s);
    }
    let _clobber = String::from("EEEEEEEEEEEEEEEEEEEEEEEEEEEE");
    println!("b={}", b);
}
