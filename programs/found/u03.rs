// OLD (bd2f16c has it too): release code depends on the history of the file in the background process. Two blocks that
// end in a panic stand in the other order, so the bytes differ from `--no-daemon`; what the program does is the same.
// See: `tovi check u03.rs` with this text first:
//   fn main() {
//       { let r = std::rc::Rc::new(std::cell::RefCell::new(vec![1, 2])); r.borrow_mut().push(3); println!("{r:?} {}", std::rc::Rc::strong_count(&r)); }
//   }
// then the text below, `tovi build --release u03.rs -o a/x`, `tovi build --release --no-daemon u03.rs -o b/x`, `cmp a/x b/x`.
use std::collections::{BTreeMap, BTreeSet, HashSet};
fn main() {
    { let mut h = std::collections::BinaryHeap::new(); for i in [3, 9, 4] { h.push(i); } println!("{:?} {:?}", h.pop(), h.into_sorted_vec()); }
    { let r = std::rc::Rc::new(std::cell::RefCell::new(vec![1, 2])); r.borrow_mut().push(3); println!("{r:?} {}", std::rc::Rc::strong_count(&r)); }
}