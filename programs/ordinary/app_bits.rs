//! Bit sets with set operators, and a sieve and a graph colouring that use them.
use std::fmt;
use std::iter::FromIterator;
use std::ops::{BitAnd, BitOr, BitOrAssign, BitXor, Not, RangeInclusive, Sub};

#[derive(Clone, PartialEq, Eq, Hash, Default)]
pub struct BitSet { words: Vec<u64> }

impl BitSet {
    const BITS: usize = u64::BITS as usize;
    pub fn new() -> Self { Self::default() }
    fn split(i: usize) -> (usize, u64) { (i / Self::BITS, 1 << (i % Self::BITS)) }
    pub fn insert(&mut self, i: usize) -> bool {
        let (w, m) = Self::split(i);
        if w >= self.words.len() { self.words.resize(w + 1, 0); }
        let new = self.words[w] & m == 0;
        self.words[w] |= m;
        new
    }
    pub fn remove(&mut self, i: usize) -> bool {
        let (w, m) = Self::split(i);
        let Some(word) = self.words.get_mut(w) else { return false };
        let had = *word & m != 0;
        *word &= !m;
        while self.words.last() == Some(&0) { self.words.pop(); }
        had
    }
    pub fn contains(&self, i: usize) -> bool { let (w, m) = Self::split(i); self.words.get(w).is_some_and(|x| x & m != 0) }
    pub fn len(&self) -> usize { self.words.iter().map(|w| w.count_ones() as usize).sum() }
    pub fn iter(&self) -> Bits<'_> { Bits { words: &self.words, at: 0, current: self.words.first().copied().unwrap_or(0) } }
    pub fn is_subset(&self, o: &BitSet) -> bool { self.words.iter().enumerate().all(|(i, w)| w & !o.words.get(i).copied().unwrap_or_default() == 0) }
    fn zip(&self, o: &BitSet, f: impl Fn(u64, u64) -> u64) -> BitSet {
        let n = self.words.len().max(o.words.len());
        let get = |s: &BitSet, i: usize| s.words.get(i).copied().unwrap_or(0);
        let mut words: Vec<u64> = (0..n).map(|i| f(get(self, i), get(o, i))).collect();
        words.truncate(words.iter().rposition(|&w| w != 0).map_or(0, |p| p + 1));
        BitSet { words }
    }
}
pub struct Bits<'a> { words: &'a [u64], at: usize, current: u64 }
impl Iterator for Bits<'_> {
    type Item = usize;
    fn next(&mut self) -> Option<usize> {
        while self.current == 0 { self.at += 1; self.current = *self.words.get(self.at)?; }
        let low = self.current.trailing_zeros() as usize;
        self.current &= self.current - 1;
        Some(self.at * 64 + low)
    }
}
macro_rules! operator {
    ($($name:ident $method:ident $op:expr;)*) => { $(
        impl $name for &BitSet { type Output = BitSet; fn $method(self, o: &BitSet) -> BitSet { self.zip(o, $op) } }
    )* };
}
operator! { BitAnd bitand |a, b| a & b; BitOr bitor |a, b| a | b; BitXor bitxor |a, b| a ^ b; Sub sub |a, b| a & !b; }
impl BitOrAssign<&BitSet> for BitSet { fn bitor_assign(&mut self, o: &BitSet) { *self = &*self | o } }
impl FromIterator<usize> for BitSet { fn from_iter<I: IntoIterator<Item = usize>>(it: I) -> Self { let mut s = BitSet::new(); s.extend(it); s } }
impl Extend<usize> for BitSet { fn extend<I: IntoIterator<Item = usize>>(&mut self, it: I) { for i in it { self.insert(i); } } }
impl<'a> IntoIterator for &'a BitSet { type Item = usize; type IntoIter = Bits<'a>; fn into_iter(self) -> Bits<'a> { self.iter() } }
impl From<RangeInclusive<usize>> for BitSet { fn from(r: RangeInclusive<usize>) -> Self { r.collect() } }
impl fmt::Debug for BitSet { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.debug_set().entries(self).finish() } }
impl fmt::Binary for BitSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if f.alternate() { f.write_str("0b")?; }
        let mut words = self.words.iter().rev();
        match words.next() { None => f.write_str("0"), Some(top) => { write!(f, "{top:b}")?; words.try_for_each(|w| write!(f, "_{w:064b}")) } }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Flags(u8);
impl Flags { const READ: Flags = Flags(1); const WRITE: Flags = Flags(1 << 1); const RUN: Flags = Flags(1 << 2); fn has(self, o: Flags) -> bool { self.0 & o.0 == o.0 } }
impl BitOr for Flags { type Output = Flags; fn bitor(self, o: Flags) -> Flags { Flags(self.0 | o.0) } }
impl Not for Flags { type Output = Flags; fn not(self) -> Flags { Flags(!self.0 & 0b111) } }

fn sieve(n: usize) -> BitSet {
    let mut s = BitSet::from(2..=n);
    let mut p = 2;
    while p * p <= n { if s.contains(p) { (p * p..=n).step_by(p).for_each(|m| { s.remove(m); }); } p += 1; }
    s
}

fn colour(edges: &[(usize, usize)], n: usize) -> Vec<usize> {
    let mut near = vec![BitSet::new(); n];
    for &(a, b) in edges { near[a].insert(b); near[b].insert(a); }
    let mut colours: Vec<Option<usize>> = vec![None; n];
    for v in 0..n {
        let used: BitSet = near[v].iter().filter_map(|u| colours[u]).collect();
        colours[v] = (0..).find(|&c| !used.contains(c));
    }
    colours.into_iter().flatten().collect()
}

fn main() {
    let a: BitSet = [1, 3, 5, 64, 200].into_iter().collect();
    let b: BitSet = (0..70).step_by(3).chain([200]).collect();
    println!("{:?} {:?}\n{:?}\n{:?} {}", &a & &b, &a - &b, &a ^ &b, (&a | &b).len(), a.len());
    println!("{a:#b}\n{:b} {:b}", BitSet::from(0..=3), BitSet::new());
    let mut c = a.clone();
    println!("{} {} {} {}", c.remove(200), c.remove(200), c.words.len(), c.is_subset(&a));
    c |= &b;
    println!("{} {}", c == (&a | &b), a.is_subset(&c));
    let primes = sieve(1000);
    println!("{} primes, last {:?}", primes.len(), primes.iter().last());
    println!("{:?}", colour(&[(0, 1), (1, 2), (2, 0), (2, 3), (3, 4), (4, 0)], 6));
    let f = Flags::READ | Flags::RUN;
    println!("{f:?} {} {} {:?}", f.has(Flags::READ), f.has(Flags::WRITE), !f);
}
