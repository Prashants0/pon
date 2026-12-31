// rustc (debug & -O): compiles and prints "0..3 2 4"; Tovi (debug & --release): error[returns-local-reference], as if the program were wrong, instead of `unsupported` (f5c7a651 too).
fn f() -> &'static std::ops::Range<i32> { &(0..3) }
fn g() -> &'static dyn Fn(i32) -> i32 { &|x| x + 1 }
fn a(x: i32) -> i32 { x }
fn h() -> &'static fn(i32) -> i32 { &(a as fn(i32) -> i32) }
fn main() { println!("{:?} {} {}", f(), g()(1), h()(4)); }
