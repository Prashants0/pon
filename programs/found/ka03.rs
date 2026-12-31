// Both debug and release: rustc rejects E0599 because N lacks Clone, Tovi accepts.
struct N;
impl IntoIterator for N {
    type Item = i32;
    type IntoIter = std::ops::Range<i32>;
    fn into_iter(self) -> Self::IntoIter { 0..1 }
}
fn main() { (0..1).flat_map(|_| N).clone(); }
