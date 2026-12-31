// HIGH | WRONG ACCEPT: forwarded `$x:ty` skips `rustc` hard error on `$y:pat` (`expected pattern, found 'ty' metavariable`) and falls through to arm 2 (prints `2`) | crates/tovi_front/src/macros/rules.rs:487-501
macro_rules! inner {
    ($y:pat) => { 1 };
    ($($t:tt)*) => { 2 };
}
macro_rules! outer {
    ($x:ty) => { inner!($x) };
}
fn main() {
    println!("{}", outer!(i32));
}
