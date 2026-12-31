// Fault (Low, NEW: 4126ab8c refuses it at once): time doubles with each level of enums that all have no values, used twice each.
// rustc needs no time; `tovi check` 24 levels 0.5 s, 26: 1.9 s, 28: 7.7 s, 30 (this file): 31 s.
// Place: crates/tovi_front/src/check/cover.rs:316 (none_in): only types that surely HAVE a value are remembered (`with`), not those without.
// Cure: remember both answers, for example a list of (type, answer).
// rustc: accepts, prints 1.  Tovi: the same, after half a minute.
use std::convert::Infallible; enum E0 { A(Infallible), B(Infallible) }
enum E1 { A(E0), B(E0) }
enum E2 { A(E1), B(E1) }
enum E3 { A(E2), B(E2) }
enum E4 { A(E3), B(E3) }
enum E5 { A(E4), B(E4) }
enum E6 { A(E5), B(E5) }
enum E7 { A(E6), B(E6) }
enum E8 { A(E7), B(E7) }
enum E9 { A(E8), B(E8) }
enum E10 { A(E9), B(E9) }
enum E11 { A(E10), B(E10) }
enum E12 { A(E11), B(E11) }
enum E13 { A(E12), B(E12) }
enum E14 { A(E13), B(E13) }
enum E15 { A(E14), B(E14) }
enum E16 { A(E15), B(E15) }
enum E17 { A(E16), B(E16) }
enum E18 { A(E17), B(E17) }
enum E19 { A(E18), B(E18) }
enum E20 { A(E19), B(E19) }
enum E21 { A(E20), B(E20) }
enum E22 { A(E21), B(E21) }
enum E23 { A(E22), B(E22) }
enum E24 { A(E23), B(E23) }
enum E25 { A(E24), B(E24) }
enum E26 { A(E25), B(E25) }
enum E27 { A(E26), B(E26) }
enum E28 { A(E27), B(E27) }
enum E29 { A(E28), B(E28) }
fn f(r: Result<i32, E29>) -> i32 { let Ok(x) = r; x } fn main() { println!("{}", f(Ok(1))); }
