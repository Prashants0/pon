// Both debug and release: rustc rejects E0623 (the bound for `i32` hides the `impl` for every lifetime), Tovi accepted.
trait Ever<'z> { type P; }
impl<'z> Ever<'z> for i32 { type P = &'z u8; }
fn f<'t, 'u>(_: &'t u8, y: &'u u8) -> <i32 as Ever<'u>>::P where i32: Ever<'t> { y }
fn main() { println!("{}", f(&1, &2)); }
