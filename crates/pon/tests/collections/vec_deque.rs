use std::collections::VecDeque;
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

fn run<T: Ord + Clone + Debug>(seed: u64, steps: u32, most: usize, item: impl Fn(u32) -> T) -> u64 {
    let mut r = Rng(seed);
    let mut h = 0xcbf29ce484222325u64;
    let mut d: VecDeque<T> = VecDeque::new();
    // The same as a list, done the simple way.
    let mut v: Vec<T> = vec![];
    for step in 0..steps {
        let x = item(r.below(1000) as u32);
        let n = d.len();
        let i = r.below(n as u64 + 1) as usize;
        match r.below(64) {
            0..12 => { d.push_back(x.clone()); v.push(x); }
            12..22 => { d.push_front(x.clone()); v.insert(0, x); }
            22..29 => { let y = d.pop_front(); mix(&mut h, &format!("{y:?}")); if n > 0 { v.remove(0); } }
            29..36 => { let y = d.pop_back(); mix(&mut h, &format!("{y:?}")); v.pop(); }
            36..39 => { d.insert(i, x.clone()); v.insert(i, x); }
            39..42 => { let y = d.remove(i); mix(&mut h, &format!("{y:?}")); if i < n { v.remove(i); } }
            42 => { d.rotate_left(i); v.rotate_left(i); }
            43 => { d.rotate_right(i); v.rotate_right(i); }
            44 => if i < n { let j = r.below(n as u64) as usize; d.swap(i, j); v.swap(i, j); }
            45 => { let mut b = d.split_off(i); mix(&mut h, &format!("{b:?}")); b.append(&mut d); d = b; v.rotate_left(i); }
            46 => { let k = r.below(5) as usize; d.truncate(n - k.min(n)); v.truncate(n - k.min(n)); }
            47 => { let j = i + r.below((n - i) as u64 + 1) as usize; let a: Vec<T> = d.drain(i..j).collect(); let b: Vec<T> = v.drain(i..j).collect(); if a != b { panic!("drain") } }
            48 => { let mut n = 0; d.retain(|_| { n += 1; n % 5 != 0 }); let mut n = 0; v.retain(|_| { n += 1; n % 5 != 0 }); }
            49 => { let all: Vec<T> = (0..r.below(9)).map(|i| item(i as u32)).collect(); d.extend(all.iter().cloned()); v.extend(all); }
            50 => { d.make_contiguous().sort(); v.sort(); mix(&mut h, &format!("{:?}", d.binary_search(&x).is_ok())); }
            51 => { for y in d.iter_mut().rev().step_by(3) { *y = x.clone(); } for y in v.iter_mut().rev().step_by(3) { *y = x.clone(); } }
            52 => { if let Some(y) = d.front_mut() { *y = x.clone(); v[0] = x.clone(); } if let Some(y) = d.back_mut() { *y = x.clone(); v[n - 1] = x; } }
            53 => { d = d.into_iter().rev().collect(); v.reverse(); }
            54 => { let c = d.clone(); mix(&mut h, &format!("{} {:?} {}", c == d, c.cmp(&d), c == v)); d = VecDeque::from(Vec::from(c)); }
            55 => { d.resize(n + 2, x.clone()); v.resize(n + 2, x); }
            56 => if i < n { let y = d.swap_remove_front(i); mix(&mut h, &format!("{y:?}")); v.swap(i, 0); v.remove(0); }
            57 => if i < n { let y = d.swap_remove_back(i); mix(&mut h, &format!("{y:?}")); v.swap_remove(i); }
            58 => if i < n { d[i] = x.clone(); v[i] = x; mix(&mut h, &format!("{:?} {:?}", d[i], d.get(n))); }
            59 => { for y in d.range(i..) { mix(&mut h, &format!("{y:?}")); } let mut it = d.clone().into_iter(); it.next(); it.next_back(); mix(&mut h, &format!("{:?}", it.len())); }
            60 => mix(&mut h, &format!("{} {:?} {:?}", d.contains(&x), d.front(), d.back())),
            61 => if r.below(8) == 0 { d.clear(); v.clear(); }
            _ => { let mut it = d.iter(); while let Some(x) = if r.below(2) == 0 { it.next() } else { it.next_back() } { mix(&mut h, &format!("{x:?}")); } }
        }
        while d.len() > most { d.pop_front(); v.remove(0); }
        if d.len() != v.len() || !d.iter().eq(v.iter()) || d.iter().rev().ne(v.iter().rev()) { panic!("step {step}: {d:?} {v:?}") }
        mix(&mut h, &format!("{}", d.len()));
    }
    println!("seed {seed}, at most {most}: {} hash {h:x} {:?}", d.len(), d.iter().take(3).collect::<Vec<_>>());
    h
}

fn main() {
    let mut all = 0;
    for seed in 1..=SEEDS {
        for most in [1, 3, 4, 5, 8, 9, 40, 200] { all ^= run(seed * 7919 + most as u64, 1500, most, |i| i as i32 * 5 - 40); }
        all ^= run(seed, 900, 30, |i| format!("item {i}"));
        all ^= run(seed, 900, 20, |i| (i as u8, Some(vec![i; (i % 3) as usize])));
        all ^= run(seed, 500, 20, |_| ());
    }
    println!("{all:x}");
}
