// Both debug and release: rustc rejects E0061 (`[u8]` has a `splitn` of its own, which goes first), Tovi, which has none, took the one of the trait.
trait Ext { fn splitn(&self, n: i32) -> i32 { n } }
impl Ext for [u8] {}
fn main() { let v = [1u8]; println!("{}", v[..].splitn(1)); }
