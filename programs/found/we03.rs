// Fault (Medium, wrong accept, NEW with tovi-boxes2; 4126ab8c refused it): a type is without values only because of a PRIVATE field;
// outside of its module rustc does not count that (the module could change it), inside it does.
// Place: crates/tovi_front/src/check/cover.rs has_none: asks all fields. Cure: leave out a field that is private and not visible from here.
// rustc: error[E0005]: refutable pattern.  Tovi: accepted, prints "1".
mod m { use std::convert::Infallible; pub struct P { x: Infallible } }
fn f(r: Result<i32, m::P>) -> i32 { let Ok(n) = r; n }
fn main() { println!("{}", f(Ok(1))); }
