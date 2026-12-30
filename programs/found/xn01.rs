// The queue pointer and its head stayed on the stack and were loaded in every round of the inner loop.
use std::collections::VecDeque;
fn main() {
    let n = 2100000usize;
    let mut dist = vec![0usize; n];
    dist[0] = 1;
    let mut q: VecDeque<usize> = VecDeque::new();
    q.push_back(0);
    while let Some(u) = q.pop_front() {
        for j in 1..4usize {
            let v = (u * 3 + j) % n;
            if dist[v] == 0 {
                dist[v] = dist[u] + 1;
                q.push_back(v);
            }
        }
    }
    println!("{}", dist[n - 1]);
}
