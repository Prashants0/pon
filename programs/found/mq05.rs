// HIGH | WRONG ACCEPT: forwarded `$x:meta` matches `$y:stmt` (and `$x:ty`/`$x:meta` skip hard error on `$y:pat`, `$l:lifetime` skips hard error on `$b:block`); rustc rejects (`expected expression, found 'meta' metavariable`) | crates/tovi_front/src/macros/rules.rs:285-325,487-501
macro_rules! inner {
    ($y:stmt) => { 1 };
    ($($t:tt)*) => { 2 };
}
macro_rules! outer {
    ($x:meta) => { inner!($x) };
}
fn main() {
    println!("{}", outer!(inline));
}
