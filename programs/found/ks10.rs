// rustc (debug & -O): compiles and prints "0"; Tovi (debug & --release): error[returns-local-reference] (not unsupported).
fn f() -> &'static mut [i32] { &mut [1; 0] }
fn main() { println!("{}", f().len()); }
