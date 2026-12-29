// Fault (Medium, NEW: 4126ab8c refuses it): an array of `Infallible` whose length is a `const N` counts as a type without
// values. With N = 0 it has one, `[]`, so rustc wants a pattern for it. A generic function is checked with the length still open.
// Place: crates/pon_front/src/check/cover.rs:308 (none_in): `d.len > 0` is also true for an open length (types.rs is_open).
// Cure: only a known length above 0 counts: `self.tt.number_of(self.tt.len_type(d.len)).is_some_and(|n| n > 0) && ..`
// How to see it: `pon check`. Here `Err([])` really arrives at `let Ok(n) = r`, and the program reads a number that is not there.
// rustc: error[E0005]: refutable pattern in local binding (the same for `match r {}` with r: [Infallible; N]).  Pon: accepts it.
use std::convert::Infallible;
fn f<const N: usize>(r: Result<i32, [Infallible; N]>) -> i32 { let Ok(n) = r; n }
fn main() { println!("{}", f::<0>(Err([]))); }
