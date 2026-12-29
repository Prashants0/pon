use std::collections::VecDeque;
fn main() {
    let mut d: VecDeque<i32> = VecDeque::new();
    d.push_back(1);
    d.reserve(usize::MAX);
    println!("{}", d.len());
}
