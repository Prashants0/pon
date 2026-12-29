use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Debug;
use std::hash::Hash;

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

/// In an order that does not depend on the hashes.
fn sorted<T: Ord>(all: impl Iterator<Item = T>) -> Vec<T> {
    let mut v: Vec<T> = all.collect();
    v.sort();
    v
}

fn run<K: Hash + Ord + Clone + Debug, V: Clone + Debug + Ord>(seed: u64, steps: u32, span: u64, grow: u64, key: impl Fn(u32) -> K, val: impl Fn(u64) -> V) -> u64 {
    let mut r = Rng(seed);
    let mut h = 0xcbf29ce484222325u64;
    let mut m: HashMap<K, V> = HashMap::new();
    let mut up = 0;
    for step in 0..steps {
        let k = key(if r.below(3) == 0 { up += 1; up % span as u32 } else { r.below(span) as u32 });
        let what = r.below(100);
        if what < grow {
            mix(&mut h, &format!("{:?}", m.insert(k, val(r.0))));
        } else if what < 70 {
            mix(&mut h, &format!("{:?}", m.remove(&k)));
        } else if what < 75 {
            match m.entry(k) {
                Entry::Vacant(e) => { mix(&mut h, &format!("{:?}", e.key())); if r.below(2) == 0 { let v = e.insert(val(1)); *v = val(2); } else { let k = e.into_key(); mix(&mut h, &format!("{k:?}")); } }
                Entry::Occupied(mut e) => match r.below(4) {
                    0 => { mix(&mut h, &format!("{:?}", e.remove())); }
                    1 => { mix(&mut h, &format!("{:?}", e.insert(val(3)))); }
                    2 => { *e.get_mut() = val(4); mix(&mut h, &format!("{:?} {:?}", e.key(), e.get())); }
                    _ => { let (a, b) = e.remove_entry(); mix(&mut h, &format!("{a:?}{b:?}")); }
                },
            }
        } else if what < 78 {
            m.entry(k.clone()).and_modify(|v| *v = val(9)).or_insert_with(|| val(8));
            *m.entry(k).or_insert(val(7)) = val(6);
        } else if what < 84 {
            mix(&mut h, &format!("{:?} {:?} {:?}", m.get(&k), m.contains_key(&k), m.get_key_value(&k)));
            if let Some(v) = m.get_mut(&k) { *v = val(step as u64); }
            mix(&mut h, &format!("{:?}", m.remove_entry(&k)));
        } else if what < 87 {
            for v in m.values_mut() { *v = v.clone().max(val(5)); }
            for (_, v) in &mut m { *v = v.clone().min(val(77)); }
            mix(&mut h, &format!("{:?} {:?}", sorted(m.keys()), sorted(m.values())));
        } else if what < 89 {
            let c = m.clone();
            mix(&mut h, &format!("{} {}", c == m, c.len()));
            mix(&mut h, &format!("{:?}", sorted(c.into_iter())));
        } else if what == 90 {
            let odd = sorted(m.keys().cloned()).into_iter().step_by(1 + r.below(4) as usize).collect::<HashSet<K>>();
            m.retain(|k, v| { if odd.contains(k) { *v = val(12); true } else { false } });
        } else if what == 91 {
            let c: HashMap<K, V> = m.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            mix(&mut h, &format!("{}", c == m));
            m = c;
            m.extend((0..r.below(9)).map(|i| (key(i as u32), val(i))));
        } else if what == 92 && r.below(3) == 0 {
            let all = sorted(m.drain());
            mix(&mut h, &format!("{all:?} {}", m.is_empty()));
            m.extend(all.into_iter().rev());
        } else if what == 93 && r.below(4) == 0 {
            m.clear();
        } else if what == 94 {
            let mut c = HashMap::with_capacity(r.below(50) as usize);
            for (k, v) in &m { c.insert(k.clone(), v.clone()); }
            mix(&mut h, &format!("{} {}", c == m, c.contains_key(&k)));
            c.reserve(100);
            c.remove(&k);
            mix(&mut h, &format!("{} {}", c == m, sorted(c.into_keys()).len()));
        }
        if step % 64 == 0 {
            let all: BTreeMap<&K, &V> = m.iter().collect();
            mix(&mut h, &format!("{all:?}"));
            if all.len() != m.len() || !all.iter().all(|(k, v)| m.get(*k) == Some(*v)) { panic!("lost") }
        }
    }
    println!("seed {seed} span {span}: len {} hash {h:x}", m.len());
    h
}

fn sets<T: Hash + Ord + Clone + Debug>(seed: u64, steps: u32, span: u64, item: impl Fn(u32) -> T) -> u64 {
    let mut r = Rng(seed);
    let mut h = 0xcbf29ce484222325u64;
    let (mut a, mut b) = (HashSet::new(), HashSet::new());
    for step in 0..steps {
        let x = item(r.below(span) as u32);
        let grow = 25 + step % 40;
        let what = r.below(100) as u32;
        if what < grow {
            mix(&mut h, &format!("{}", if r.below(3) == 0 { b.insert(x) } else { a.insert(x) }));
        } else if what < 70 {
            mix(&mut h, &format!("{}", if r.below(3) == 0 { b.remove(&x) } else { a.remove(&x) }));
        } else if what < 76 {
            mix(&mut h, &format!("{:?} {:?} {}", a.take(&x), b.get(&x), a.contains(&x)));
            mix(&mut h, &format!("{:?}", b.replace(x)));
        } else if what < 83 {
            mix(&mut h, &format!("{:?} {:?}", sorted(a.union(&b)), sorted(a.intersection(&b))));
            mix(&mut h, &format!("{:?} {:?}", sorted(a.difference(&b)), sorted(b.symmetric_difference(&a))));
        } else if what < 86 {
            mix(&mut h, &format!("{} {} {} {}", (&a | &b).len(), (&a & &b).len(), (&a - &b).len(), (&a ^ &b).len()));
        } else if what < 89 {
            let c: HashSet<T> = sorted(a.iter()).into_iter().filter(|_| r.below(3) > 0).cloned().collect();
            mix(&mut h, &format!("{} {} {} {}", c.is_subset(&a), c.is_superset(&a), a.is_superset(&c), a.is_disjoint(&b)));
            mix(&mut h, &format!("{} {}", a == b, c.is_disjoint(&(&a - &c))));
        } else if what == 93 {
            a.extend(b.drain());
        } else if what == 94 {
            a.retain(|y| *y > x);
        } else if what == 95 {
            b = sorted(b.clone().into_iter()).into_iter().collect();
            b.extend(sorted(a.iter()).into_iter().take(3).cloned());
        }
        if step % 64 == 0 { mix(&mut h, &format!("{:?} {:?}", sorted(a.iter()), sorted(b.iter()))); }
    }
    println!("sets, seed {seed} span {span}: {} {} hash {h:x}", a.len(), b.len());
    h
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Name { Short(u8), Pair(i32, String), Unit }

/// All of these have the same hash.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Same(u32);
impl Hash for Same { fn hash<H: std::hash::Hasher>(&self, state: &mut H) { state.write_u8(1) } }

/// Not even equal to itself.
#[derive(Debug, Clone)]
struct Never(u32);
impl PartialEq for Never { fn eq(&self, _: &Never) -> bool { false } }
impl Eq for Never {}
impl Hash for Never { fn hash<H: std::hash::Hasher>(&self, state: &mut H) { state.write_u32(self.0 % 50) } }

/// Equal ones have different hashes.
struct Fickle(u32, u32);
impl PartialEq for Fickle { fn eq(&self, other: &Fickle) -> bool { self.0 == other.0 } }
impl Eq for Fickle {}
impl Hash for Fickle { fn hash<H: std::hash::Hasher>(&self, state: &mut H) { state.write_u32(self.1) } }

/// What becomes of such keys is not specified, but it ends, and every entry is there once.
fn contradictory() {
    let mut m = HashMap::new();
    for i in 0..700 { m.insert(Never(i), i); *m.entry(Never(i)).or_insert(0) += 1; }
    println!("{} {}", m.len(), m.contains_key(&Never(3)) || m.remove(&Never(4)).is_some());
    m.retain(|k, _| k.0 % 3 == 0);
    println!("{} {}", m.len(), m.values().sum::<u32>());
    let mut m = HashMap::new();
    for i in 0..3000 { m.insert(Fickle(i % 900, i % 1700), i); m.remove(&Fickle(i % 70, i % 9)); }
    let n = m.len();
    m.retain(|_, v| *v % 2 == 0);
    println!("{} {}", m.len() <= n, m.drain().count() <= n);
}

/// Up to many entries and down to none, with all of them looked for on the way.
fn many(n: u32, key: impl Fn(u32) -> u64) {
    let mut m = HashMap::new();
    let mut r = Rng(n as u64);
    for i in 0..n {
        if let Entry::Vacant(e) = m.entry(key(i)) { let mut e = e.insert_entry(i); *e.get_mut() += 1; if i % 5 == 0 { e.remove(); } }
        if i % 777 == 0 && !(0..=i).all(|i| m.get(&key(i)).copied() == if i % 5 == 0 { None } else { Some(i + 1) }) { panic!("lost before {i}") }
    }
    let mut left: Vec<u32> = (0..n).collect();
    let mut sum = m.len() as u64;
    while !left.is_empty() {
        let i = left.swap_remove(r.below(left.len() as u64) as usize);
        if let Some(v) = m.remove(&key(i)) { sum = sum.wrapping_mul(31) + v as u64; }
        if left.len() % 777 == 0 && !left.iter().all(|&i| m.contains_key(&key(i)) == (i % 5 != 0)) { panic!("lost with {} left", left.len()) }
    }
    println!("{sum:x} {}", m.len());
}

fn main() {
    contradictory();
    many(9000, |i| i as u64);
    many(6000, |i| (i as f64 / 10.0).to_bits());
    many(5000, |i| (i as u64) << 44);
    let mut all = 0u64;
    for seed in 1..=SEEDS {
        let grow = 25 + seed * 7 % 40;
        for span in [3u64, 7, 12, 25, 80, 160, 700, 3000] { all ^= run(seed * 7919 + span, 1200, span, grow, |i| i as i64 * 3 - 50, |v| v as u16); }
        for shift in [8, 20, 32, 52] { all ^= run(seed + shift, 1000, 500, grow, |i| (i as u64) << shift, |v| v as u8); }
        all ^= run(seed, 800, 150, grow, |i| format!("key{i}"), |v| vec![v as u8; (v % 4) as usize]);
        all ^= run(seed, 800, 60, grow, |i| (i % 7, format!("{i}")), |_| ());
        all ^= run(seed, 800, 90, grow, |i| match i % 3 { 0 => Name::Short(i as u8), 1 => Name::Pair(-(i as i32), i.to_string()), _ => Name::Unit }, |v| format!("v{}", v % 100));
        all ^= run(seed, 800, 50, grow, Same, |v| (v as u32, Some(v)));
        for span in [4u64, 12, 25, 90, 400] { all ^= sets(seed * 7919 + span, 900, span, |i| i as i32 * 5 - 40); }
        all ^= sets(seed, 700, 70, |i| format!("item {i}"));
        all ^= sets(seed, 700, 60, |i| (i % 4 == 0, char::from(b'a' + (i % 26) as u8), i));
    }
    println!("{all:x}");
}
