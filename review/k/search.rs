// ARM64 release performance regression only. rustc -O, Pon db46abdbf and d83fa3e33 print 16.
// On the M4, five paired runs gave median retired instructions 1467.79M -> 1605.55M (+9.39%).
// Applying only d83fa3e33's ra.rs to db46abdbf gives the exact same executable as d83fa3e33.
// crates/pon_emit/src/ra.rs:568-581 and 1087. The changed spill weights put the queue
// pointer and head on the stack inside the three-iteration loop. Both paths now reload
// both [sp+8] and [sp+16] before b.lo, even if the loop takes another turn.
// Suggested repair: account for transfers where the bundle is split. Prefer keeping
// these two values in registers over the cold growth path, or sink reloads to loop exits.
// Source is the local runtime library benchmark bfs.pon.
use std::collections::VecDeque;
fn main() {
    let n = 3000000usize;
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
