use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;
use std::fmt::Debug;

// How many times all of it is done.
const SEEDS: u64 = 1;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 { (self.next() >> 11) % n }
}

fn mix(h: &mut u64, s: &str) {
    for b in s.bytes() { *h = (*h ^ b as u64).wrapping_mul(0x100000001b3); }
}

fn run<T: Ord + Clone + Debug>(seed: u64, steps: u32, span: u64, grow: u64, item: impl Fn(u32) -> T) -> u64 {
    let mut r = Rng(seed);
    let mut h = 0xcbf29ce484222325u64;
    let mut a = BinaryHeap::new();
    for step in 0..steps {
        let x = item(r.below(span) as u32);
        let what = r.below(100);
        if what < grow {
            a.push(x);
            mix(&mut h, &format!("{:?}", a.peek()));
        } else if what < 80 {
            mix(&mut h, &format!("{:?}", a.pop()));
        } else if what < 84 {
            let n = r.below(1 + a.len() as u64 * 2);
            a.extend((0..n).map(|_| item(r.below(span) as u32)));
            while a.len() > 900 { a.pop(); }
        } else if what < 87 {
            let n = r.below(30);
            let mut b: BinaryHeap<T> = (0..n).map(|_| item(r.below(span) as u32)).collect();
            mix(&mut h, &format!("{b:?}"));
            a.append(&mut b);
            mix(&mut h, &format!("{} {}", a.len(), b.is_empty()));
        } else if what < 90 {
            mix(&mut h, &format!("{:?}", a.clone().into_sorted_vec()));
        } else if what < 92 {
            let mut n = 0;
            let part = 2 + r.below(20);
            a.retain(|_| { n += 1; n % part != 1 });
        } else if what == 92 {
            let v = a.into_vec();
            mix(&mut h, &format!("{v:?}"));
            a = BinaryHeap::from(v);
        } else if what == 93 && r.below(3) == 0 {
            let v: Vec<T> = a.drain().collect();
            mix(&mut h, &format!("{} {:?}", a.len(), v.last()));
            a.extend(v.into_iter().rev());
        } else if what == 94 {
            for x in a.clone() { mix(&mut h, &format!("{x:?}")); }
            for x in a.iter().rev() { mix(&mut h, &format!("{x:?}")); }
        }
        if step % 16 == 0 { mix(&mut h, &format!("{a:?} {:?}", a.as_slice().first())); }
    }
    println!("seed {seed} span {span}: {} hash {h:x}", a.len());
    h
}

/// The one with the least cost comes first; of two with the same, `at` does not count.
#[derive(Debug, Clone)]
struct Task { cost: u32, at: usize }
impl PartialEq for Task { fn eq(&self, other: &Self) -> bool { self.cost == other.cost } }
impl Eq for Task {}
impl Ord for Task { fn cmp(&self, other: &Self) -> Ordering { other.cost.cmp(&self.cost) } }
impl PartialOrd for Task { fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) } }

fn main() {
    let mut all = 0;
    for seed in 1..=SEEDS {
        let grow = 30 + seed * 7 % 30;
        for span in [3u64, 50, 2000] { all ^= run(seed * 7919 + span, 1200, span, grow, |i| i as i32 * 5 - 40); }
        all ^= run(seed, 700, 70, grow, |i| Reverse(format!("item {i}")));
        all ^= run(seed, 900, 300, grow, |i| Task { cost: i / 10, at: i as usize });
        all ^= run(seed, 700, 60, grow, |i| (Reverse(i % 7), Some(i % 5), vec![i; (i % 3) as usize]));
    }
    println!("{all:x}");
}
