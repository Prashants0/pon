use std::collections::BinaryHeap;
#[derive(PartialEq, Eq, PartialOrd, Ord, Debug)] struct P { a: i32, b: String }
fn main() { let mut h = BinaryHeap::new(); h.push(P { a: 3, b: "x".into() }); h.push(P { a: 2, b: "y".into() });
 if let Some(mut p) = h.peek_mut() { println!("{} {}", p.a, p.b); p.a = 1; p.b.push('z'); }
 { let p = h.peek_mut().unwrap(); println!("{:?} {}", *p, p.b.len()); }
 let mut t = BinaryHeap::from(vec![(1, 2), (3, 4)]); t.peek_mut().unwrap().0 = 0; println!("{:?} {:?}", h.into_sorted_vec(), t.into_sorted_vec()); }
