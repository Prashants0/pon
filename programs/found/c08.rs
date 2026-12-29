use std::collections::VecDeque;

struct EmptyBigHint;
impl Iterator for EmptyBigHint {
    type Item = i32;
    fn next(&mut self) -> Option<i32> { None }
    fn size_hint(&self) -> (usize, Option<usize>) { (usize::MAX, None) }
}

fn main() {
    let d: VecDeque<i32> = EmptyBigHint.collect();
    println!("{}", d.len());
}
