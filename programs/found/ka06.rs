// Both debug and release: rustc rejects E0220 for the missing associated type, Tovi accepts.
trait A { const K: i32 = 1; const N: i32 = Self::Missing::K; }
fn main() {}
