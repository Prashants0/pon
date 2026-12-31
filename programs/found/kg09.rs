// Both debug and release: rustc rejects E0597 (`PartialEq` requires `T: Ever` where `Ever: 'static`), Tovi accepts (same for Clone/PartialOrd/Debug/Display/Default); tovi55 does it too.
trait Ever: 'static {}
impl Ever for &'static str {}
struct S<T>(T);
impl<T: Ever + PartialEq> PartialEq for S<T> { fn eq(&self, o: &Self) -> bool { self.0 == o.0 } }
fn main() { let s = String::from("hi"); let _ = S(s.as_str()) == S(s.as_str()); }
