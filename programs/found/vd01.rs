// DROP MISSING, debug and --release, pon-threads2 927946c4. rustc: "d2 d1" and 101; Pon: "d2" and 101: the finished receiver `Some(D(1))` is not dropped
// when the argument panics. The same for Option/Result::unwrap_or, or, and, xor, ok_or, expect; right with the closure
// methods (unwrap_or_else, map ..), zip, replace, insert, and with methods of own types.
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
fn b(x: D) -> D { if std::env::args().count() > 0 { panic!("b") } x }
fn main() { let _r = Some(D(1)).unwrap_or(b(D(2))); }
