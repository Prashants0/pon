// `append` with a key that is in both maps: if the drop of the old value panics, the entry is gone.
use std::collections::BTreeMap;
struct V(bool);
impl Drop for V { fn drop(&mut self) { if self.0 && !std::thread::panicking() { panic!("old value") } } }
fn main() {
    let mut a: BTreeMap<i32, V> = [(1, V(false)), (2, V(true)), (3, V(false))].into();
    let mut b: BTreeMap<i32, V> = [(2, V(false))].into();
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| a.append(&mut b)));
    println!("{} {:?}", a.len(), a.keys().collect::<Vec<_>>());
}
