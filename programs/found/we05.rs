// Fault (Low, valid Rust refused, not new): `match e {}` on a value of a type without values, the usual way to end such a branch.
// Place: crates/tovi_front/src/check/cover.rs missing: without rows it gives `_` at once, before it asks has_none; the same for `(_, false)` on `(Infallible, bool)`.
// Here rustc wants no `has_value`: also `match *r {}` behind a reference is accepted.
// rustc: "3 ok".  Tovi: error[non-exhaustive]: this `match` does not cover `_`; every value needs an arm
use std::convert::Infallible;
fn f(r: Result<i32, Infallible>) -> i32 { match r { Ok(n) => n, Err(e) => match e {} } }
fn g(r: &Infallible) -> i32 { match *r {} }
fn h(v: (Infallible, bool)) { match v { (_, false) => {} } }
fn main() { let _ = (g as fn(&Infallible) -> i32, h as fn((Infallible, bool))); println!("{} ok", f(Ok(3))); }
