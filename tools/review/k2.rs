fn main() { let v = vec![(); usize::MAX]; println!("{:?} {:?}", v.iter().nth(usize::MAX - 1), v.iter().next_back()); }
