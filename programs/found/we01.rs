// Fault (Medium, wrong accept, NEW with tovi-boxes2; 4126ab8c refused it): a `Box` of a type without values counts as a type without values.
// Place: crates/tovi_front/src/check/cover.rs has_none: a `Box` goes the way of a struct, with the type in it as its field.
// Cure: `if self.tt.boxed(t).is_some() { return false }` before that.
// rustc: error[E0005]: refutable pattern.  Tovi: accepted, prints "1".
use std::convert::Infallible;
fn f(r: Result<i32, Box<Infallible>>) -> i32 { let Ok(n) = r; n }
fn main() { println!("{}", f(Ok(1))); }
