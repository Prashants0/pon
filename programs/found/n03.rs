// Refusal of valid program (Piece 2, fcafcd1 / 33ccd3d, z09 neighbourhood): turbofish on local generic items named `None` fails.
// crates/tovi_front/src/parse.rs:1431-1434 returns K::Nothing immediately on `None::<...>` before checking for `(` or `::`.
// How to see it:
//   rustc --edition=2024 n03.rs -o /tmp/n03_r && /tmp/n03_r   # prints "5 hi 9"
//   tovi25 build n03.rs -o /tmp/n03_p                         # fails: error[unsupported]: expected an enum variant
// (Also `struct None<T>(T); impl<T> None<T> { fn make() -> i32 { 1 } }` with `None::<i32>::make()` fails with a syntax error.)
fn None<T>(x: T) -> T { x }
fn main() {
    let f: fn(i32) -> i32 = None::<i32>;
    println!("{} {} {}", None(5), None::<&str>("hi"), f(9));
}
