// d: "`PartialEq<E>` is implemented for `&i32` already".
// rustc 1.100.1: prints `true`
// Tovi: exit 1: error[conflicting-impls]: `PartialEq<E>` is implemented for `&i32` already
// Place: the check for conflicting impls takes the built-in ones of `&A` for every right side.
struct E(i32);
impl PartialEq<E> for &i32 { fn eq(&self, o: &E) -> bool { **self == o.0 } }
fn main() { let x = 7; println!("{}", &x == E(7)); }
