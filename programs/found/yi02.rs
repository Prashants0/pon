// Fault (Medium, speed, --release): going through a VecDeque takes about 3 times as long as before aa67343a, and 1.5 times
// (`iter`, `iter_mut`) to 10 times (`contains`) as long as in Rust. The output is right.
// Place: crates/tovi_front/src/collections.tovi, DequeIter/DequeIterMut `next` and `next_back`: `head = wrap(i + 1, cap)` makes each
// step wait for the comparison of the step before. Before, `head` only grew and was masked.
// Possible repair: as in Rust, two plain ranges (up to the end of the memory, then from its start), changed once.
// be4bdae6 repaired `fold` (sum, for_each, max) and indexing, but not `next`: `for`, `contains` (`any`), `position` and
// `enumerate` are still at 172 to 177 (before 61 to 63). Missing: two ranges in `next`, and `any`/`position`/`find` over two slices.
// How to see it: tovi build --release yi02.rs -o yi02 && time ./yi02 0   (1: iter_mut, 2: contains)
// million cycles for 60,000 rounds: iter: rustc 125, 569e96ca 61, aa67343a 192. iter_mut: 133, 61, 195. contains: 18, 61, 190.
use std::collections::VecDeque;
fn main() {
    let k: u32 = std::env::args().nth(1).unwrap().parse().unwrap();
    let mut d: VecDeque<u64> = VecDeque::with_capacity(1024);
    for i in 0..950 {
        d.push_back(i);
    }
    let mut x = 0u64;
    for r in 0..60_000u64 {
        match k {
            0 => for a in d.iter() { x = x.wrapping_add(*a); },
            1 => for a in d.iter_mut() { *a += 1; },
            _ => x += d.contains(&(1 << 40)) as u64,
        }
        d[3] = d[3].wrapping_add(r & 1);
    }
    println!("{x} {}", d[7]);
}
