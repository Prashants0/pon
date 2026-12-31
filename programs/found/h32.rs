// d: "`S::f` is defined more than once", though the two are for different types.
// rustc 1.100.1: prints `1 2`
// Tovi: exit 1: error[duplicate-name]: `S::f` is defined more than once
// Place: names are kept as `S::f` without the arguments of the type.
struct S<T>(T);
impl S<i32> { fn f(&self) -> i32 { 1 } }
impl S<String> { fn f(&self) -> i32 { 2 } }
fn main() { println!("{} {}", S(1).f(), S(String::new()).f()); }
