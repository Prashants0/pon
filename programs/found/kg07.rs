// Both debug and release: rustc rejects E0308 (early-bound 'a in `T: Tr<'a>` cannot satisfy `for<'a> fn`), Tovi accepts; tovi55 does it too.
trait Tr<'a> {}
struct S;
impl<'a> Tr<'a> for S {}
fn early<'a, T: Tr<'a>>(_s: &'a str, _t: T) {}
fn main() { let _p: for<'a> fn(&'a str, S) = early; }
