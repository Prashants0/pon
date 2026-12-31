// A set of small numbers stored as bits: set operations through operators, iteration, and a sieve as a use.
use std::fmt;
use std::ops::{BitAnd, BitOr, BitOrAssign, BitXor, Not, Sub};

#[derive(Clone, PartialEq, Eq, Hash, Default)]
pub struct BitSet {
    words: Vec<u64>,
    size: usize,
}

pub struct Ones<'a> {
    words: &'a [u64],
    current: u64,
    index: usize,
}

impl Iterator for Ones<'_> {
    type Item = usize;
    fn next(&mut self) -> Option<usize> {
        while self.current == 0 {
            self.index += 1;
            self.current = *self.words.get(self.index)?;
        }
        let bit = self.current.trailing_zeros() as usize;
        self.current &= self.current - 1;
        Some(self.index * 64 + bit)
    }
}

impl BitSet {
    pub fn new(size: usize) -> Self {
        BitSet { words: vec![0; size.div_ceil(64)], size }
    }

    pub fn full(size: usize) -> Self {
        !&BitSet::new(size)
    }

    fn check(&self, i: usize) {
        assert!(i < self.size, "{i} is outside a set of {} numbers", self.size);
    }

    pub fn insert(&mut self, i: usize) -> bool {
        self.check(i);
        let old = self.words[i / 64];
        self.words[i / 64] |= 1 << (i % 64);
        old != self.words[i / 64]
    }

    pub fn remove(&mut self, i: usize) -> bool {
        self.check(i);
        let old = self.words[i / 64];
        self.words[i / 64] &= !(1 << (i % 64));
        old != self.words[i / 64]
    }

    pub fn contains(&self, i: usize) -> bool {
        i < self.size && self.words[i / 64] >> (i % 64) & 1 == 1
    }

    pub fn len(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|&w| w == 0)
    }

    pub fn iter(&self) -> Ones<'_> {
        Ones { words: &self.words, current: self.words.first().copied().unwrap_or(0), index: 0 }
    }

    pub fn is_subset(&self, other: &BitSet) -> bool {
        self.words.iter().zip(&other.words).all(|(a, b)| a & !b == 0)
    }

    pub fn first_gap(&self) -> Option<usize> {
        (0..self.size).find(|&i| !self.contains(i))
    }

    fn zip_with(&self, other: &BitSet, f: impl Fn(u64, u64) -> u64) -> BitSet {
        assert_eq!(self.size, other.size, "the sets have different sizes");
        BitSet { words: self.words.iter().zip(&other.words).map(|(&a, &b)| f(a, b)).collect(), size: self.size }
    }

    /// Runs of numbers in a row, as `(first, last)`.
    pub fn ranges(&self) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        for i in self.iter() {
            match out.last_mut() {
                Some((_, last)) if *last + 1 == i => *last = i,
                _ => out.push((i, i)),
            }
        }
        out
    }
}

impl BitAnd for &BitSet {
    type Output = BitSet;
    fn bitand(self, other: &BitSet) -> BitSet {
        self.zip_with(other, |a, b| a & b)
    }
}
impl BitOr for &BitSet {
    type Output = BitSet;
    fn bitor(self, other: &BitSet) -> BitSet {
        self.zip_with(other, |a, b| a | b)
    }
}
impl BitXor for &BitSet {
    type Output = BitSet;
    fn bitxor(self, other: &BitSet) -> BitSet {
        self.zip_with(other, |a, b| a ^ b)
    }
}
impl Sub for &BitSet {
    type Output = BitSet;
    fn sub(self, other: &BitSet) -> BitSet {
        self.zip_with(other, |a, b| a & !b)
    }
}
impl Not for &BitSet {
    type Output = BitSet;
    fn not(self) -> BitSet {
        let mut words: Vec<u64> = self.words.iter().map(|w| !w).collect();
        if self.size % 64 != 0 {
            if let Some(last) = words.last_mut() {
                *last &= (1 << (self.size % 64)) - 1;
            }
        }
        BitSet { words, size: self.size }
    }
}
impl BitOrAssign<&BitSet> for BitSet {
    fn bitor_assign(&mut self, other: &BitSet) {
        *self = &*self | other;
    }
}

impl Extend<usize> for BitSet {
    fn extend<I: IntoIterator<Item = usize>>(&mut self, iter: I) {
        for i in iter {
            self.insert(i);
        }
    }
}

impl<'a> IntoIterator for &'a BitSet {
    type Item = usize;
    type IntoIter = Ones<'a>;
    fn into_iter(self) -> Ones<'a> {
        self.iter()
    }
}

impl fmt::Debug for BitSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

impl fmt::Display for BitSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parts: Vec<String> = self.ranges().iter().map(|&(a, b)| if a == b { a.to_string() } else { format!("{a}-{b}") }).collect();
        write!(f, "{{{}}}", parts.join(","))
    }
}

impl fmt::Binary for BitSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bits: String = (0..self.size).rev().map(|i| if self.contains(i) { '1' } else { '0' }).collect();
        f.pad_integral(true, "0b", &bits)
    }
}

fn from_list(size: usize, items: &[usize]) -> BitSet {
    let mut set = BitSet::new(size);
    set.extend(items.iter().copied());
    set
}

fn primes_below(n: usize) -> BitSet {
    let mut sieve = BitSet::full(n);
    for i in [0, 1] {
        if i < n {
            sieve.remove(i);
        }
    }
    let mut p = 2;
    while p * p < n {
        if sieve.contains(p) {
            for multiple in (p * p..n).step_by(p) {
                sieve.remove(multiple);
            }
        }
        p += 1;
    }
    sieve
}

fn main() {
    let a = from_list(20, &[1, 2, 3, 5, 8, 13, 19]);
    let b = from_list(20, &[2, 3, 4, 5, 6, 13, 14]);
    println!("a = {a}  b = {b}");
    println!("a & b = {}", &a & &b);
    println!("a | b = {}", &a | &b);
    println!("a ^ b = {}", &a ^ &b);
    println!("a - b = {}", &a - &b);
    println!("!a    = {}", !&a);
    println!("{:?} len {} first gap {:?}", &a & &b, a.len(), (&a | &from_list(20, &[0])).first_gap());
    println!("{a:b} {a:#b} {:#012b} {:>8b}|", from_list(5, &[0, 4]), from_list(3, &[1]));
    println!("subset: {} {} {}", (&a & &b).is_subset(&a), a.is_subset(&b), BitSet::new(20).is_subset(&b));

    let primes = primes_below(200);
    println!("{} primes below 200, the last {:?}", primes.len(), primes.iter().last());
    println!("{primes}");
    let twins: Vec<(usize, usize)> = primes.iter().filter(|&p| primes.contains(p + 2)).map(|p| (p, p + 2)).collect();
    println!("{} twin pairs, e.g. {:?}", twins.len(), &twins[twins.len() - 3..]);
    let odd: BitSet = {
        let mut s = BitSet::new(200);
        s.extend((1..200).step_by(2));
        s
    };
    let odd_composites = &odd - &primes;
    println!("odd numbers that are not prime, below 60: {:?}", odd_composites.iter().take_while(|&n| n < 60).collect::<Vec<_>>());
    let mut seen = BitSet::new(130);
    let mut inserted = 0;
    for n in (0..500).map(|i| i * i % 127) {
        inserted += usize::from(seen.insert(n));
    }
    seen |= &from_list(130, &[128, 129]);
    println!("{inserted} squares mod 127; with two more: {} in {} ranges; sum {}", seen.len(), seen.ranges().len(), (&seen).into_iter().sum::<usize>());
    println!("{} {} {:?}", BitSet::new(0).is_empty(), BitSet::full(64).len(), BitSet::full(70).iter().skip(62).collect::<Vec<_>>());
}
