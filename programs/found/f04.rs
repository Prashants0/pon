// WRONG RESULT (silent). A macro that calls the global f() calls the caller's closure f instead, when that one is
// bound in a nested pattern. rustc prints "7 3", Tovi "3 3".
macro_rules! call { () => { f() } }
fn f() -> i32 { 7 }
fn main() { let ((f, _), _) = ((|| 3, 0), 0); println!("{} {}", call!(), f()); }
