use std::collections::VecDeque;

fn main() {
    let d: VecDeque<()> = VecDeque::with_capacity(usize::MAX);
    println!("{}", d.len());
}
