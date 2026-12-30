//! Iterators of one's own and an extension trait with adapters.
use std::collections::HashMap;
use std::hash::Hash;
use std::iter::{FusedIterator, Peekable};

#[derive(Clone, Debug)]
struct Primes { found: Vec<u32>, next: u32 }
impl Primes { fn new() -> Self { Primes { found: Vec::new(), next: 2 } } }
impl Iterator for Primes {
    type Item = u32;
    fn next(&mut self) -> Option<u32> {
        loop {
            let n = self.next;
            self.next = n.checked_add(1)?;
            if self.found.iter().take_while(|&&p| p * p <= n).all(|p| n % p != 0) { self.found.push(n); return Some(n); }
        }
    }
}

struct Groups<I: Iterator, F, K> { inner: Peekable<I>, key: F, _k: std::marker::PhantomData<K> }
impl<I, F, K> Iterator for Groups<I, F, K> where I: Iterator, F: FnMut(&I::Item) -> K, K: PartialEq {
    type Item = (K, Vec<I::Item>);
    fn next(&mut self) -> Option<Self::Item> {
        let first = self.inner.next()?;
        let key = (self.key)(&first);
        let mut group = vec![first];
        while let Some(x) = self.inner.next_if(|x| (self.key)(x) == key) { group.push(x); }
        Some((key, group))
    }
}

struct Pairs<I: Iterator> { inner: I, last: Option<I::Item> }
impl<I: Iterator> Iterator for Pairs<I> where I::Item: Clone {
    type Item = (I::Item, I::Item);
    fn next(&mut self) -> Option<Self::Item> {
        let b = self.inner.next()?;
        let a = self.last.replace(b.clone())?;
        Some((a, b))
    }
    fn size_hint(&self) -> (usize, Option<usize>) { self.inner.size_hint() }
}
impl<I: ExactSizeIterator> ExactSizeIterator for Pairs<I> where I::Item: Clone {}

#[derive(Clone)]
struct Interleave<A, B> { a: A, b: B, flip: bool }
impl<A: Iterator, B: Iterator<Item = A::Item>> Iterator for Interleave<A, B> {
    type Item = A::Item;
    fn next(&mut self) -> Option<A::Item> {
        self.flip = !self.flip;
        if self.flip { self.a.next().or_else(|| self.b.next()) } else { self.b.next().or_else(|| self.a.next()) }
    }
}
impl<A: FusedIterator, B: FusedIterator<Item = A::Item>> FusedIterator for Interleave<A, B> {}

trait IterExt: Iterator {
    fn groups<K: PartialEq, F: FnMut(&Self::Item) -> K>(self, key: F) -> Groups<Self, F, K> where Self: Sized { Groups { inner: self.peekable(), key, _k: std::marker::PhantomData } }
    fn pairs(mut self) -> Pairs<Self> where Self: Sized, Self::Item: Clone { let last = self.next(); Pairs { inner: self, last } }
    fn interleave<J: IntoIterator<Item = Self::Item>>(self, other: J) -> Interleave<Self, J::IntoIter> where Self: Sized { Interleave { a: self, b: other.into_iter(), flip: false } }
    fn counts(self) -> HashMap<Self::Item, usize> where Self: Sized, Self::Item: Eq + Hash { self.fold(HashMap::new(), |mut m, x| { *m.entry(x).or_insert(0) += 1; m }) }
    fn mean(self) -> Option<f64> where Self: Sized, Self::Item: Into<f64> {
        let (n, sum) = self.fold((0u32, 0.0), |(n, s), x| (n + 1, s + x.into()));
        (n > 0).then(|| sum / f64::from(n))
    }
    fn min_max(mut self) -> Option<(Self::Item, Self::Item)> where Self: Sized, Self::Item: PartialOrd + Clone {
        let first = self.next()?;
        Some(self.fold((first.clone(), first), |(lo, hi), x| if x < lo { (x, hi) } else if x > hi { (lo, x) } else { (lo, hi) }))
    }
}
impl<I: Iterator + ?Sized> IterExt for I {}

struct Countdown(u32);
impl Iterator for Countdown {
    type Item = u32;
    fn next(&mut self) -> Option<u32> { let n = self.0.checked_sub(1)?; self.0 = n; Some(n) }
    fn size_hint(&self) -> (usize, Option<usize>) { let n = self.0 as usize; (n, Some(n)) }
}
impl ExactSizeIterator for Countdown {}
impl DoubleEndedIterator for Countdown { fn next_back(&mut self) -> Option<u32> { None } }

fn collatz(n: u64) -> impl Iterator<Item = u64> { std::iter::successors(Some(n), |&n| match n { 1 => None, n if n % 2 == 0 => Some(n / 2), n => Some(3 * n + 1) }) }

fn main() {
    println!("{:?}", Primes::new().skip(5).step_by(3).take(6).collect::<Vec<_>>());
    println!("{:?}", Primes::new().pairs().filter(|(a, b)| b - a == 2).take(5).collect::<Vec<_>>());
    for (len, words) in "a an the cat sat on my big old mat".split(' ').groups(|w| w.len()) { println!("{len}: {}", words.join(",")); }
    let mut c: Vec<_> = "mississippi".chars().counts().into_iter().collect();
    c.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    println!("{c:?}");
    println!("{}", "ace".chars().interleave("bdfgh".chars()).collect::<String>());
    println!("{:?} {:?}", [1.5f32, 2.5, 4.0].into_iter().mean(), std::iter::empty::<i32>().mean());
    println!("{:?} {:?}", [3, 9, -2, 7].iter().min_max(), Vec::<u8>::new().into_iter().min_max());
    println!("{} {:?}", collatz(27).count(), collatz(6).collect::<Vec<_>>());
    println!("{} {:?}", Countdown(5).len(), Countdown(5).zip("abc".chars()).last());
    let p = [1, 4, 9, 16].iter().pairs();
    println!("{} {:?}", p.len(), p.map(|(a, b)| b - a).collect::<Vec<i32>>());
    let dynamic: &mut dyn Iterator<Item = u32> = &mut Countdown(4);
    println!("{:?}", dynamic.counts().len());
}
