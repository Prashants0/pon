// Daemon: after the edit (`use B as T`) `g` still calls the function for `&B`; right is 5.
struct A(i32); struct B(i32);
use A as T;
trait Tr { fn foo(self) -> i32; }
impl Tr for &B { fn foo(self) -> i32 { 1 } }
impl Tr for T { fn foo(self) -> i32 { self.0 } }
fn g() { println!("{}", B(5).foo()); }
fn main() { g(); let _ = A(1); }
