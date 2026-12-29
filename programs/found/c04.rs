use std::collections::VecDeque;

fn main() {
    let mut d = VecDeque::from([1]);
    d.reserve(usize::MAX);
    println!("{}", d.len());
}
