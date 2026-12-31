use std::collections::btree_map::{self, BTreeMap, Entry};
use std::fmt::Debug;
use std::ops::Bound;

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

fn bound(r: &mut Rng, span: u64) -> Bound<u32> {
    let k = r.below(span) as u32;
    match r.below(3) { 0 => Bound::Included(k), 1 => Bound::Excluded(k), _ => Bound::Unbounded }
}

fn run<K: Ord + Clone + Debug, V: Clone + Debug + PartialEq>(seed: u64, steps: u32, span: u64, grow: u64, key: impl Fn(u32) -> K, val: impl Fn(u64) -> V) -> u64 {
    let mut r = Rng(seed);
    let mut h = 0xcbf29ce484222325u64;
    let mut m: BTreeMap<K, V> = BTreeMap::new();
    let mut up = 0u32;
    for step in 0..steps {
        let k = key(match r.below(8) { 0 => { up += 1; up % span as u32 } 1 => span as u32 - 1 - step % span as u32, _ => r.below(span) as u32 });
        let what = r.below(100);
        if what < grow {
            let old = m.insert(k, val(r.next()));
            mix(&mut h, &format!("{old:?}"));
        } else if what < 70 {
            let old = m.remove(&k);
            mix(&mut h, &format!("{old:?}"));
        } else if what < 74 {
            match m.entry(k) {
                Entry::Vacant(e) => { mix(&mut h, &format!("{:?}", e.key())); if r.below(2) == 0 { let v = e.insert(val(1)); *v = val(2); } else { let k = e.into_key(); mix(&mut h, &format!("{k:?}")); } }
                Entry::Occupied(mut e) => match r.below(4) {
                    0 => { mix(&mut h, &format!("{:?}", e.remove())); }
                    1 => { mix(&mut h, &format!("{:?}", e.insert(val(3)))); }
                    2 => { *e.get_mut() = val(4); mix(&mut h, &format!("{:?} {:?}", e.key(), e.get())); }
                    _ => { let (a, b) = e.remove_entry(); mix(&mut h, &format!("{a:?}{b:?}")); }
                },
            }
        } else if what < 76 {
            m.entry(k.clone()).and_modify(|v| *v = val(9)).or_insert_with(|| val(8));
            *m.entry(k).or_insert(val(7)) = val(6);
        } else if what < 79 {
            mix(&mut h, &format!("{:?} {:?} {:?}", m.get(&k), m.contains_key(&k), m.get_key_value(&k)));
            if let Some(v) = m.get_mut(&k) { *v = val(step as u64); }
        } else if what < 82 {
            mix(&mut h, &format!("{:?} {:?}", m.first_key_value(), m.last_key_value()));
            if r.below(2) == 0 { mix(&mut h, &format!("{:?}", m.pop_first())); } else { mix(&mut h, &format!("{:?}", m.pop_last())); }
        } else if what < 88 {
            let (a, b) = (bound(&mut r, span), bound(&mut r, span));
            let f = |b: Bound<u32>| match b { Bound::Included(x) => Bound::Included(key(x)), Bound::Excluded(x) => Bound::Excluded(key(x)), Bound::Unbounded => Bound::Unbounded };
            let (a, b) = (f(a), f(b));
            let ok = match (&a, &b) { (Bound::Excluded(x), Bound::Excluded(y)) => x < y, (Bound::Included(x) | Bound::Excluded(x), Bound::Included(y) | Bound::Excluded(y)) => x <= y, _ => true };
            if ok {
                if r.below(2) == 0 {
                    let mut it = m.range((a, b));
                    while let Some(x) = if r.below(2) == 0 { it.next() } else { it.next_back() } { mix(&mut h, &format!("{x:?}")); }
                } else {
                    let mut it = m.range_mut((a, b));
                    let mut n = 0;
                    while let Some((k, v)) = if r.below(2) == 0 { it.next() } else { it.next_back() } { mix(&mut h, &format!("{k:?}")); n += 1; if n % 3 == 0 { *v = val(n); } }
                }
            }
        } else if what < 90 {
            let mut it = m.iter();
            while let Some(x) = if r.below(2) == 0 { it.next() } else { it.next_back() } { mix(&mut h, &format!("{x:?}")); if r.below(40) == 0 { break } }
            mix(&mut h, &format!("{:?}", it.len()));
            for v in m.values_mut().rev().take(3) { *v = val(5); }
        } else if what == 90 {
            let c = m.clone();
            mix(&mut h, &format!("{}", c == m));
            let mut it = c.into_iter();
            for _ in 0..r.below(span) { let x = if r.below(2) == 0 { it.next() } else { it.next_back() }; mix(&mut h, &format!("{x:?}")); }
            mix(&mut h, &format!("{}", it.len()));
        } else if what == 91 && r.below(4) == 0 {
            let mut n = 0u32;
            let every = 1 + r.below(5) as u32;
            m.retain(|_, v| { n += 1; if n % 7 == 0 { *v = val(0); } n % every != 0 });
        } else if what == 92 {
            let mut b = m.split_off(&k);
            mix(&mut h, &format!("{} {} {:?} {:?}", m.len(), b.len(), m.last_key_value(), b.first_key_value()));
            if r.below(2) == 0 { b.append(&mut m); mix(&mut h, &format!("{}", m.is_empty())); m = b; } else { m.append(&mut b); }
        } else if what == 93 {
            let c: BTreeMap<K, V> = m.iter().map(|(k, v)| (k.clone(), v.clone())).rev().collect();
            mix(&mut h, &format!("{}", c == m));
            m = c;
            m.extend((0..r.below(9)).map(|i| (key(i as u32), val(i))));
        } else if what == 94 && r.below(6) == 0 {
            m.clear();
        } else if what == 95 {
            let a: Vec<K> = m.clone().into_keys().collect();
            let b: Vec<V> = m.clone().into_values().collect();
            let c: Vec<&K> = m.keys().collect();
            mix(&mut h, &format!("{} {} {:?} {:?}", a.len(), b.len(), c.first(), m.values().last()));
        } else if what == 96 {
            if let Some(mut e) = m.first_entry() { mix(&mut h, &format!("{:?}", e.key())); *e.get_mut() = val(11); if r.below(2) == 0 { e.remove(); } }
            if let Some(e) = m.last_entry() { if r.below(2) == 0 { mix(&mut h, &format!("{:?}", e.remove_entry())); } }
        }
        if step % 64 == 0 {
            mix(&mut h, &format!("{m:?}"));
            let n = m.iter().count();
            if n != m.len() { panic!("{} {}", n, m.len()) }
            let ks: Vec<&K> = m.keys().collect();
            if ks.windows(2).any(|w| w[0] >= w[1]) { panic!("order") }
        }
    }
    mix(&mut h, &format!("{m:?}"));
    println!("seed {seed} span {span}: len {} hash {h:x}", m.len());
    h
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Name { Short(u8), Pair(i32, String), Unit }

fn count(m: btree_map::Iter<'_, u8, u8>) -> usize { m.count() }

fn main() {
    let mut all = 0u64;
    for seed in 1..=SEEDS {
        let grow = 20 + seed * 7 % 45;
        for span in [3u64, 11, 12, 13, 25, 80, 160, 700, 3000] {
            all ^= run(seed * 7919 + span, 1500, span, grow, |i| i as i64 * 3 - 50, |v| v as u16);
        }
        all ^= run(seed, 900, 150, grow, |i| format!("key{i}"), |v| vec![v as u8; (v % 4) as usize]);
        all ^= run(seed, 900, 60, grow, |i| (i % 7, format!("{i}")), |_| ());
        all ^= run(seed, 900, 90, grow, |i| match i % 3 { 0 => Name::Short(i as u8), 1 => Name::Pair(-(i as i32), i.to_string()), _ => Name::Unit }, |v| format!("v{}", v % 100));
        all ^= run(seed, 900, 40, grow, |i| i as u8, |v| if v % 2 == 0 { Some(Box8([v; 9])) } else { None });
    }
    println!("{all:x} {}", count(BTreeMap::from([(1, 2), (3, 4)]).iter()));
}
#[derive(Debug, Clone, PartialEq)]
struct Box8([u64; 9]);
