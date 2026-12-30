use std::collections::{BinaryHeap, LinkedList}; use std::collections::binary_heap::PeekMut;
fn main() {
    let mut h = BinaryHeap::from([1, 5, 3]); if let Some(mut p) = h.peek_mut() { *p = 0; } println!("{:?}", h.clone().into_sorted_vec()); { let mut t = h.peek_mut().unwrap(); *t -= 8; println!("{} {t:?}", *t); } println!("{:?}", h.pop()); if let Some(p) = h.peek_mut() { println!("{}", PeekMut::pop(p)); } println!("{h:?}");
    let mut s = BinaryHeap::from(["a".to_string(), "c".into()]); s.peek_mut().unwrap().push('x'); s.peek_mut().unwrap().make_ascii_uppercase(); println!("{:?}", s.into_sorted_vec());
}
