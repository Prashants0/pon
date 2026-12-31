// WRONG ACCEPT (high, older than 814f72ff; neighbour of wb03).
// rustc: E0106, missing lifetime specifier, four times. Tovi: accepted, prints 3 2 2.
// `<S as Tr>::A` in a result is refused now, but `<S as Tr<'_>>::A` is not: a written `'_` is one that is left out, too.
// Also in the results of closures (`impl Fn() -> <S as Tr<'_>>::A`), in fn pointers and in functions of traits.
// Place: traits.rs `leaves_out` gives None as soon as `of.lives` is not empty.
// Repair: in results count the ANON among `of.lives` like those that are not written.
trait Tr<'a> { type A; }
struct S; impl<'a> Tr<'a> for S { type A = &'a u8; }
trait G<T> { fn g(&self) -> i32 { 2 } } impl<T> G<T> for S {}
trait Q { fn m() -> <S as Tr<'_>>::A; }
fn m() -> <S as Tr<'_>>::A { &3 }
fn q() -> impl G<<S as Tr<'_>>::A> { S }
fn r(_: &u8, _: &u8) -> Box<dyn G<<S as Tr<'_>>::A>> { Box::new(S) }
fn main() { println!("{} {} {}", m(), q().g(), r(&1, &2).g()); }
