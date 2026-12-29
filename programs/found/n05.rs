// Internal check fails ("regions do not fit", flow/generic.rs) in a compiler with debug assertions; found by tests/changed.rs on Linux.
// rustc refuses (E0220): `Ord` has no associated type `Out`. The release compiler refuses it too.
trait A { type Out; fn out(&self) -> Self::Out; }
trait S<X>: Ord<Out = X> {}
struct H<'a>(&'a str);
impl<'a> A for H<'a> { type Out = &'a str; fn out(&self) -> &'a str { self.0 } }
impl<'a> S<&'a str> for H<'a> {}
fn r<X, T: S<X>>(t: &T) -> X { t.out() }
fn main() { let s = String::from("safe"); println!("{}", r(&H(&s))); }
