// VALID, BUT REFUSED, AND THE REASON IS WRONG (low, old).
// rustc prints a 2. Tovi: `<u8 as Plain>::B` does not implement `Plain` (it is `u8`, which does), and for `r`:
// this result is a reference, but there is no parameter that it could borrow from (rustc takes the `'_` in `x`).
trait Plain { type B; } impl Plain for u8 { type B = u8; }
trait Tr<'a> { type A; } struct S; impl<'a> Tr<'a> for S { type A = &'a u8; }
fn q<T>(_: T) where <u8 as Plain>::B: Plain { println!("a"); }
fn r(x: <S as Tr<'_>>::A) -> &u8 { x }
fn main() { q(1); println!("{}", r(&2)); }
