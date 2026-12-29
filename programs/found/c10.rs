use std::collections::VecDeque;

fn main() {
    let d = VecDeque::from([10, 20]);
    let mut r = 0usize..=0;
    let _ = r.next_back();
    println!("{:?}", d.range(r).copied().collect::<Vec<_>>());
}
