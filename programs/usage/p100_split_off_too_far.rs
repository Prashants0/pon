use std::collections::LinkedList;
fn main() { let a: Vec<String> = std::env::args().collect(); let mut l = LinkedList::from([1, 2]); println!("{l:?}"); let r = l.split_off(a.len() + 2); println!("{r:?}"); }
