// HIGH | WRONG RESULT: forwarded `$x:expr` matched against `$y:pat` prints `2` instead of rustc's `1` (`begins` restricts `Expr` to literals for `Pattern`) | crates/tovi_front/src/macros/rules.rs:487-500
macro_rules! inner {
    ($y:pat) => { 1 };
    ($($t:tt)*) => { 2 };
}
macro_rules! outer {
    ($x:expr) => { inner!($x) };
}
fn main() {
    println!("{}", outer!(x));
}
