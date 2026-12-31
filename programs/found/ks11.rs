// rustc (debug & -O): compiles and prints "1"; Tovi (debug & --release): error[returns-local-reference] (not unsupported).
fn f() -> &'static i32 { &match 0 { _ => 1 } }
fn main() { println!("{}", f()); }
