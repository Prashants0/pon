use std::collections::BTreeSet;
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

fn run<T: Ord + Clone + Debug>(seed: u64, steps: u32, span: u64, item: impl Fn(u32) -> T) -> u64 {
    let mut r = Rng(seed);
    let mut h = 0xcbf29ce484222325u64;
    let (mut a, mut b) = (BTreeSet::new(), BTreeSet::new());
    for step in 0..steps {
        let x = item(r.below(span) as u32);
        let grow = 25 + step % 40;
        let what = r.below(100) as u32;
        if what < grow {
            mix(&mut h, &format!("{}", if r.below(3) == 0 { b.insert(x) } else { a.insert(x) }));
        } else if what < 70 {
            mix(&mut h, &format!("{}", if r.below(3) == 0 { b.remove(&x) } else { a.remove(&x) }));
        } else if what < 73 {
            mix(&mut h, &format!("{:?} {:?} {}", a.take(&x), b.get(&x), a.contains(&x)));
        } else if what < 75 {
            mix(&mut h, &format!("{:?} {:?} {:?}", b.replace(x), a.first(), b.last()));
        } else if what < 78 {
            mix(&mut h, &format!("{:?} {:?}", a.pop_first(), b.pop_last()));
        } else if what < 83 {
            for x in a.union(&b) { mix(&mut h, &format!("{x:?}")); }
            mix(&mut h, "|");
            for x in a.intersection(&b) { mix(&mut h, &format!("{x:?}")); }
            mix(&mut h, "|");
            for x in a.difference(&b) { mix(&mut h, &format!("{x:?}")); }
            mix(&mut h, "|");
            for x in b.symmetric_difference(&a) { mix(&mut h, &format!("{x:?}")); }
        } else if what < 86 {
            mix(&mut h, &format!("{:?} {:?} {:?} {:?}", &a | &b, &a & &b, &a - &b, &a ^ &b));
        } else if what < 89 {
            let c: BTreeSet<T> = a.iter().filter(|_| r.below(3) > 0).cloned().collect();
            mix(&mut h, &format!("{} {} {} {}", c.is_subset(&a), c.is_superset(&a), a.is_superset(&c), a.is_disjoint(&b)));
            mix(&mut h, &format!("{} {} {:?} {:?}", a == b, a < b, a.cmp(&b), c.is_disjoint(&(&a - &c))));
        } else if what < 92 {
            let y = item(r.below(span) as u32);
            let (from, to) = if x < y { (x, y) } else { (y, x) };
            for x in a.range(from.clone()..to.clone()) { mix(&mut h, &format!("{x:?}")); }
            for x in a.range(from..=to).rev() { mix(&mut h, &format!("{x:?}")); }
        } else if what == 92 {
            let mut c = a.split_off(&x);
            mix(&mut h, &format!("{a:?} {c:?}"));
            a.append(&mut c);
        } else if what == 93 {
            let mut c = b.clone();
            a.append(&mut c);
            mix(&mut h, &format!("{} {}", a.len(), c.is_empty()));
        } else if what == 94 {
            let mut n = 0;
            a.retain(|_| { n += 1; n % 4 != 0 });
        } else if what == 95 {
            let v: Vec<T> = b.clone().into_iter().rev().collect();
            b = v.into_iter().collect();
            b.extend(a.iter().take(3).cloned());
        }
        if step % 64 == 0 { mix(&mut h, &format!("{a:?} {b:?} {}", a.iter().count() == a.len())); }
    }
    println!("seed {seed} span {span}: {} {} hash {h:x}", a.len(), b.len());
    h
}

fn main() {
    let mut all = 0;
    for seed in 1..=SEEDS {
        for span in [4u64, 12, 25, 90, 400, 2000] { all ^= run(seed * 7919 + span, 1200, span, |i| i as i32 * 5 - 40); }
        all ^= run(seed, 700, 70, |i| format!("item {i}"));
        all ^= run(seed, 700, 60, |i| (i % 4 == 0, char::from(b'a' + (i % 26) as u8), i));
    }
    println!("{all:x}");
}
