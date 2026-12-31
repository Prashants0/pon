// rustc --edition=2024 (debug and -O): refuses with E0038 (the trait `T` is not dyn compatible).
// Tovi (debug and --release): accepts and exits 0 (also for `where Self: Clone`, and supertrait `where Self: Sized`).
// Place: crates/tovi_front/src/object.rs:80 (`not_an_object` checks `sig.supers`, not `sig.around.gen_.bounds`).
trait T where Self: Sized { fn v(&self) -> i32; }
struct S;
impl T for S { fn v(&self) -> i32 { 1 } }
fn main() { let s = S; let _r: &dyn T = &s; }
