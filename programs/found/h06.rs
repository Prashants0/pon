// a: for a receiver `&S` a method of a trait goes before the inherent one.
// rustc 1.100.1: prints `2 2`
// Tovi: prints `2 1`
// Place: check/call.rs `probe`: at the step `&S` by value it takes `Some(k) if borrow.is_none()` for the trait, but looks at `own_function` of `&S` only for S itself.
struct S;
trait A { fn f(&self) -> i32 { 1 } }
impl A for S {}
impl S { fn f(&self) -> i32 { 2 } }
fn main() { println!("{} {}", S.f(), (&S).f()); }
