// A bloom filter and a count-min sketch over an own hasher, used to find words seen before without keeping them.
use std::collections::HashSet;
use std::hash::{BuildHasher, Hash, Hasher};
use std::marker::PhantomData;

/// FNV-1a, 64 bits, with a seed mixed in first.
#[derive(Clone, Copy)]
struct Fnv(u64);

impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Seeded(u64);

impl BuildHasher for Seeded {
    type Hasher = Fnv;
    fn build_hasher(&self) -> Fnv {
        let mut h = Fnv(0xcbf2_9ce4_8422_2325);
        h.write(&self.0.to_le_bytes());
        h
    }
}

struct Bloom<T: ?Sized, S = Seeded> {
    bits: Vec<u64>,
    size: usize,
    hashes: u32,
    build: S,
    added: usize,
    _of: PhantomData<fn(&T)>,
}

impl<T: Hash + ?Sized> Bloom<T> {
    /// A filter for about `expected` items with about one wrong "yes" in `1 / rate`.
    fn for_items(expected: usize, rate: f64) -> Self {
        let ln2 = std::f64::consts::LN_2;
        let size = ((-(expected as f64) * rate.ln()) / (ln2 * ln2)).ceil().max(8.0) as usize;
        let hashes = ((size as f64 / expected.max(1) as f64) * ln2).round().clamp(1.0, 16.0) as u32;
        Bloom::with(size, hashes, Seeded(17))
    }
}

impl<T: Hash + ?Sized, S: BuildHasher> Bloom<T, S> {
    fn with(size: usize, hashes: u32, build: S) -> Self {
        Bloom { bits: vec![0; size.div_ceil(64)], size, hashes, build, added: 0, _of: PhantomData }
    }
    fn places(&self, item: &T) -> impl Iterator<Item = usize> + use<T, S> {
        // Two hashes give all the others: h1 + i * h2.
        let full = self.build.hash_one(item);
        let (h1, h2) = (full as u32 as u64, (full >> 32) | 1);
        let size = self.size as u64;
        (0..self.hashes as u64).map(move |i| (h1.wrapping_add(i.wrapping_mul(h2)) % size) as usize)
    }
    fn insert(&mut self, item: &T) -> bool {
        let mut new = false;
        for place in self.places(item) {
            let (word, bit) = (place / 64, 1u64 << (place % 64));
            new |= self.bits[word] & bit == 0;
            self.bits[word] |= bit;
        }
        self.added += new as usize;
        new
    }
    fn may_contain(&self, item: &T) -> bool {
        self.places(item).all(|place| self.bits[place / 64] & (1 << (place % 64)) != 0)
    }
    fn fill(&self) -> f64 {
        self.bits.iter().map(|w| w.count_ones() as f64).sum::<f64>() / self.size as f64
    }
}

struct CountMin<const ROWS: usize, const COLS: usize> {
    counts: [[u32; COLS]; ROWS],
}

impl<const ROWS: usize, const COLS: usize> CountMin<ROWS, COLS> {
    fn new() -> Self {
        CountMin { counts: [[0; COLS]; ROWS] }
    }
    fn column<T: Hash + ?Sized>(row: usize, item: &T) -> usize {
        (Seeded(row as u64 * 7919 + 1).hash_one(item) % COLS as u64) as usize
    }
    fn add<T: Hash + ?Sized>(&mut self, item: &T) {
        for (row, counts) in self.counts.iter_mut().enumerate() {
            counts[Self::column(row, item)] += 1;
        }
    }
    fn estimate<T: Hash + ?Sized>(&self, item: &T) -> u32 {
        self.counts.iter().enumerate().map(|(row, counts)| counts[Self::column(row, item)]).min().unwrap_or(0)
    }
}

#[derive(Hash, PartialEq, Eq, Clone, Debug)]
struct Visit {
    user: u32,
    page: String,
    mobile: bool,
}

fn word(n: u64) -> String {
    // Words from a number: no library for random text needed.
    const SYLLABLES: [&str; 12] = ["ka", "to", "mi", "re", "su", "no", "la", "ve", "di", "po", "zu", "he"];
    let mut n = n.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 20;
    let mut out = String::new();
    for _ in 0..3 + n % 3 {
        out.push_str(SYLLABLES[(n % 12) as usize]);
        n /= 12;
    }
    out
}

fn main() {
    let hash = |text: &str| Seeded(0).hash_one(text);
    println!("{:016x} {:016x} {:016x}", hash(""), hash("a"), hash("tovi"));
    println!("{:016x} {:016x}", Seeded(1).hash_one(42u32), Seeded(1).hash_one((1u8, "x", [3u16; 2])));
    println!("{}", (1..=6).map(word).collect::<Vec<_>>().join(" "));

    let mut filter: Bloom<str> = Bloom::for_items(500, 0.01);
    println!("bits {}, hashes {}", filter.size, filter.hashes);
    let known: Vec<String> = (0..500).map(word).collect();
    let fresh = known.iter().filter(|w| filter.insert(w)).count();
    let exact: HashSet<&String> = known.iter().collect();
    println!("{fresh} looked new of {} different; fill {:.3}", exact.len(), filter.fill());
    println!("all known found: {}", known.iter().all(|w| filter.may_contain(w)));
    let others: Vec<String> = (10_000..12_000).map(word).filter(|w| !exact.contains(w)).collect();
    let wrong = others.iter().filter(|w| filter.may_contain(w)).count();
    println!("wrong yes for {wrong} of {} others", others.len());

    let mut tiny: Bloom<Visit, Seeded> = Bloom::with(64, 3, Seeded(99));
    let visits = [
        Visit { user: 1, page: "/home".into(), mobile: false },
        Visit { user: 2, page: "/home".into(), mobile: true },
        Visit { user: 1, page: "/home".into(), mobile: false },
        Visit { user: 1, page: "/docs".into(), mobile: false },
        Visit { user: 2, page: "/home".into(), mobile: true },
    ];
    println!("{:?}", visits.iter().map(|v| tiny.insert(v)).collect::<Vec<_>>());
    println!("{} added, bits {:064b}", tiny.added, tiny.bits[0]);
    println!("{}", tiny.may_contain(&Visit { user: 3, page: "/none".into(), mobile: true }));

    let mut numbers: Bloom<u64> = Bloom::for_items(10, 0.001);
    for n in (0..100).step_by(10) {
        numbers.insert(&n);
    }
    println!("{:?}", (0..100).filter(|n| numbers.may_contain(n)).collect::<Vec<u64>>());

    let mut sketch: CountMin<4, 64> = CountMin::new();
    let text = "the quick brown fox jumps over the lazy dog and the dog barks at the fox while the bird sings";
    for w in text.split(' ') {
        sketch.add(w);
    }
    for w in ["the", "dog", "fox", "bird", "cat"] {
        println!("{w}: about {}, really {}", sketch.estimate(w), text.split(' ').filter(|x| *x == w).count());
    }
    for n in 0..5000u32 {
        sketch.add(&(n % 50));
    }
    println!("{:?}", [0u32, 7, 49, 50].map(|n| sketch.estimate(&n)));
    println!("{}", sketch.counts.iter().map(|r| r.iter().sum::<u32>().to_string()).collect::<Vec<_>>().join(","));
}
