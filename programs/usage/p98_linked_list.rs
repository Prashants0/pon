use std::collections::LinkedList;
fn main() {
    let mut l = LinkedList::new(); l.push_back(2); l.push_back(3); l.push_front(1); println!("{l:?} {} {:?} {:?}", l.len(), l.front(), l.back()); println!("{:?} {:?}", l.pop_front(), l.pop_back()); let mut m: LinkedList<i32> = (4..8).collect(); l.append(&mut m); println!("{l:?} {m:?} {}", m.is_empty());
    for x in l.iter_mut() { *x *= 2 } println!("{:?}", l.iter().rev().collect::<Vec<_>>()); let r = l.split_off(2); println!("{l:?} {r:?} {}", l.contains(&4)); if let Some(x) = l.front_mut() { *x = 9 } if let Some(x) = l.back_mut() { *x = 1 } println!("{l:?} {}", l < r); let v: Vec<i32> = r.into_iter().rev().collect(); println!("{v:?}"); l.extend([5, 6]); l.extend(&[7]); let c = l.clone(); println!("{} {:?}", c == l, LinkedList::from([1, 2])); l.clear(); println!("{l:?} {}", l.len()); let d: LinkedList<String> = Default::default(); println!("{d:?}"); for x in &c { print!("{x} ") } println!(); let mut s = LinkedList::from(["a".to_string()]); s.push_back("b".into()); drop(s);
    println!("{:?} {}", c.iter().max(), c.iter().len());
}
