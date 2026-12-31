// small: other calls of Ord; old, also in tovi74, written in the comment there | crates/tovi_front/src/collections.tovi look_up, edge
// Rust goes through the keys of a node one by one; Tovi halves for keys larger than 8 bytes. Seen only by an Ord that prints or counts. Repair: one by one if `cmp` is written by the program.
// rustc: <1 0><2 0><2 1><3 0><3 1><3 2><4 0><4 1><4 2><4 3><5 0><5 1><5 2><5 3><5 4><6 0><6 1><6 2><6 3><6 4><6 5><7 0><7 1><7 2><7 3><7 4><7 5><7 6><8 0><8 1><8 2><8 3><8 4><8 5><8 6><8 7>
// rustc: <7 0><7 1><7 2><7 3><7 4><7 5><7 6><7 7>true
// Tovi 135b11480: <1 0><2 0><2 1><3 1><3 2><4 2><4 3><5 2><5 3><5 4><6 3><6 4><6 5><7 3><7 5><7 6><8 4><8 6><8 7>
// Tovi 135b11480: <7 4><7 7>true
use std::cmp::Ordering; #[derive(PartialEq, Eq)] struct K(i32, i32, i32);
impl PartialOrd for K { fn partial_cmp(&self, o: &K) -> Option<Ordering> { Some(self.cmp(o)) } } impl Ord for K { fn cmp(&self, o: &K) -> Ordering { print!("<{} {}>", self.0, o.0); self.0.cmp(&o.0) } }
fn main() { let mut m = std::collections::BTreeMap::new(); for i in 0..9 { m.insert(K(i, 0, 0), ()); } println!(); println!("{}", m.contains_key(&K(7, 0, 0))); }
