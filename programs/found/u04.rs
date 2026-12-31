// OLD (bd2f16c has it too): the order of names in a message depends on the history of the file in the background process.
// See: `tovi check u04.rs` with only `trait B { fn f(&self) -> i32; } fn main() {}`, then with the text below:
// "of the traits `B` and `A`"; with --no-daemon "`A` and `B`". The same for error[conflicting-impls], which even moves to
// another line: `trait A {} impl<T: Clone> A for T {} impl A for i32 {}` (and says `impl A for #0`).
trait A { fn f(&self) -> i32; }
trait B { fn f(&self) -> i32; }
fn g<T: A + B>(t: T) -> i32 { t.f() }
fn main() {}
