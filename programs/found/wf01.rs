// Fault (Medium, WRONG ACCEPT, NEW: 4126ab8c refuses it): an array of `Infallible` whose length is a `const N` counts as a type
// without values. With N = 0 it has one, `[]`, so rustc wants a pattern for it. A generic function is checked with the length open.
// Place: crates/tovi_front/src/check/cover.rs:308 (none_in): `d.len > 0` is also true for an open length (types.rs is_open).
// Cure: only a known length above 0 counts: `self.tt.number_of(self.tt.len_type(d.len)).is_some_and(|n| n > 0) && ..`
// How to see it: build and run.
// rustc: error[E0005]: refutable pattern in local binding.  Tovi: accepts it, prints 3.
// The same fault with `f::<0>(..)`: the check of the function finds nothing, its copy then fails, and Tovi refuses with a message that
// has nothing to do with it: "error[endless-types]: `f` needs itself again for ever larger types". Also for `match r {}` with
// r: [Infallible; N], and for a struct W<T, const N: usize>([T; N]) with T = Infallible.
use std::convert::Infallible;
fn f<const N: usize>(r: Result<i32, [Infallible; N]>) -> i32 { let Ok(n) = r; n }
fn main() { println!("{}", f::<2>(Ok(3))); }
