// OLD (bd2f16c has it too), WRONG OUTPUT from the background process: a method added to a type does not make the
// functions again that call a function of a trait by that name. Rust takes the type's own one.
// See: `tovi run u02.rs` without the last line prints 1. Add the last line, `tovi run u02.rs`: still 1.
// `tovi run --no-daemon u02.rs` and rustc print 100. With another result type an error is missed in the same way.
struct K(i32);
trait Size { fn size(&self) -> i32; }
impl Size for K { fn size(&self) -> i32 { self.0 } }
fn show(k: &K) { println!("{}", k.size()); }
fn main() { show(&K(1)); }
impl K { fn size(&self) -> i32 { 100 } }
