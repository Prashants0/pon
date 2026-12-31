// VALID, BUT REFUSED, AND THE REASON IS WRONG (low; refused before 0b09b1f3 too, with another text).
// rustc prints 1 1 2. Tovi: error[unknown-constant]: the trait `X` has no constant `N`.  (It has one.)
// `<Self as X>::N` in a trait; `Self::N` there and `<Self as X>::N` in an `impl` are right.
// Place: check.rs, the new part "Only what the trait has can be meant by `<T as Trait>::NAME`"; `arity`/`named_callee` give
// nothing for the `Self` of a trait. The same text comes for `<str as Tr>::f` as a value, where `f` is a function.
trait X { const N: i32 = 1; const M: i32 = <Self as X>::N + 1; }
trait Y: X { const N2: i32 = <Self as X>::N; fn f() -> i32 { <Self as X>::N } }
impl X for u8 {}
impl Y for u8 {}
fn main() { println!("{} {} {}", <u8 as Y>::N2, <u8 as Y>::f(), <u8 as X>::M); }
