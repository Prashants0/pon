//! Iterator adapters written as a library: an extension trait with a blanket impl,
//! adapter structs with their own `Iterator` impls, and free functions returning `impl Iterator`.
use std::collections::{BTreeMap, VecDeque};
use std::fmt::Display;
use std::iter::{FusedIterator, Peekable};

pub struct Windowed<I: Iterator> {
    inner: I,
    window: VecDeque<I::Item>,
    size: usize,
}

impl<I> Iterator for Windowed<I>
where
    I: Iterator,
    I::Item: Clone,
{
    type Item = Vec<I::Item>;

    fn next(&mut self) -> Option<Self::Item> {
        while self.window.len() < self.size {
            self.window.push_back(self.inner.next()?);
        }
        let result = self.window.iter().cloned().collect();
        self.window.pop_front();
        Some(result)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let (low, high) = self.inner.size_hint();
        let adjust = |n: usize| (n + self.window.len() + 1).saturating_sub(self.size);
        (adjust(low), high.map(adjust))
    }
}

/// Groups neighbours for which `key` gives the same value.
pub struct ChunkBy<I: Iterator, K, F> {
    inner: Peekable<I>,
    key: F,
    _key: std::marker::PhantomData<K>,
}

impl<I: Iterator, K: PartialEq, F: FnMut(&I::Item) -> K> Iterator for ChunkBy<I, K, F> {
    type Item = (K, Vec<I::Item>);

    fn next(&mut self) -> Option<Self::Item> {
        let first = self.inner.next()?;
        let key = (self.key)(&first);
        let mut group = vec![first];
        while let Some(next) = self.inner.next_if(|item| (self.key)(item) == key) {
            group.push(next);
        }
        Some((key, group))
    }
}

pub struct Interleave<A, B> {
    a: A,
    b: B,
    take_b: bool,
}

impl<A: Iterator, B: Iterator<Item = A::Item>> Iterator for Interleave<A, B> {
    type Item = A::Item;

    fn next(&mut self) -> Option<A::Item> {
        self.take_b = !self.take_b;
        if self.take_b {
            self.a.next().or_else(|| self.b.next())
        } else {
            self.b.next().or_else(|| self.a.next())
        }
    }
}

pub struct RunningFold<I, S, F> {
    inner: I,
    state: S,
    step: F,
}

impl<I: Iterator, S: Clone, F: FnMut(&S, I::Item) -> S> Iterator for RunningFold<I, S, F> {
    type Item = S;

    fn next(&mut self) -> Option<S> {
        let item = self.inner.next()?;
        self.state = (self.step)(&self.state, item);
        Some(self.state.clone())
    }
}

impl<I: FusedIterator, S: Clone, F: FnMut(&S, I::Item) -> S> FusedIterator for RunningFold<I, S, F> {}

/// Every `step`-th item from the front and from the back.
pub struct Strided<I> {
    inner: I,
    step: usize,
}

impl<I: ExactSizeIterator + DoubleEndedIterator> Iterator for Strided<I> {
    type Item = I::Item;
    fn next(&mut self) -> Option<I::Item> {
        let item = self.inner.next()?;
        for _ in 1..self.step.min(self.inner.len() + 1) {
            self.inner.next();
        }
        Some(item)
    }
}

impl<I: ExactSizeIterator + DoubleEndedIterator> DoubleEndedIterator for Strided<I> {
    fn next_back(&mut self) -> Option<I::Item> {
        let extra = self.inner.len().checked_sub(1)? % self.step;
        for _ in 0..extra {
            self.inner.next_back();
        }
        self.inner.next_back()
    }
}

pub trait IterExt: Iterator + Sized {
    fn windowed(self, size: usize) -> Windowed<Self>
    where
        Self::Item: Clone,
    {
        assert!(size > 0, "window size must not be zero");
        Windowed { inner: self, window: VecDeque::with_capacity(size), size }
    }

    fn chunk_by<K: PartialEq, F: FnMut(&Self::Item) -> K>(self, key: F) -> ChunkBy<Self, K, F> {
        ChunkBy { inner: self.peekable(), key, _key: std::marker::PhantomData }
    }

    fn interleave<B: IntoIterator<Item = Self::Item>>(self, other: B) -> Interleave<Self, B::IntoIter> {
        Interleave { a: self, b: other.into_iter(), take_b: false }
    }

    fn running<S: Clone, F: FnMut(&S, Self::Item) -> S>(self, init: S, step: F) -> RunningFold<Self, S, F> {
        RunningFold { inner: self, state: init, step }
    }

    fn strided(self, step: usize) -> Strided<Self>
    where
        Self: ExactSizeIterator + DoubleEndedIterator,
    {
        Strided { inner: self, step: step.max(1) }
    }

    fn counts(self) -> BTreeMap<Self::Item, usize>
    where
        Self::Item: Ord,
    {
        let mut counts = BTreeMap::new();
        for item in self {
            *counts.entry(item).or_insert(0) += 1;
        }
        counts
    }

    fn min_max(mut self) -> Option<(Self::Item, Self::Item)>
    where
        Self::Item: PartialOrd + Clone,
    {
        let first = self.next()?;
        Some(self.fold((first.clone(), first), |(min, max), item| {
            if item < min {
                (item, max)
            } else if item > max {
                (min, item)
            } else {
                (min, max)
            }
        }))
    }

    fn joined(self, separator: &str) -> String
    where
        Self::Item: Display,
    {
        let mut out = String::new();
        for (i, item) in self.enumerate() {
            if i > 0 {
                out.push_str(separator);
            }
            out += &item.to_string();
        }
        out
    }

    fn try_collect_vec<T, E>(self) -> Result<Vec<T>, (usize, E)>
    where
        Self: Iterator<Item = Result<T, E>>,
    {
        let mut out = Vec::with_capacity(self.size_hint().0);
        for (index, item) in self.enumerate() {
            out.push(item.map_err(|e| (index, e))?);
        }
        Ok(out)
    }
}

impl<I: Iterator> IterExt for I {}

fn primes() -> impl Iterator<Item = u32> {
    let mut found: Vec<u32> = Vec::new();
    (2..).filter(move |&n| {
        let prime = found.iter().take_while(|&&p| p * p <= n).all(|p| n % p != 0);
        if prime {
            found.push(n);
        }
        prime
    })
}

fn collatz(start: u64) -> impl Iterator<Item = u64> {
    std::iter::successors(Some(start), |&n| match n {
        1 => None,
        n if n % 2 == 0 => Some(n / 2),
        n => Some(3 * n + 1),
    })
}

fn digits(n: u64) -> impl DoubleEndedIterator<Item = u8> + ExactSizeIterator {
    n.to_string().into_bytes().into_iter().map(|b| b - b'0')
}

fn merge_sorted<'a, T: Ord + 'a>(a: impl IntoIterator<Item = &'a T>, b: impl IntoIterator<Item = &'a T>) -> impl Iterator<Item = &'a T> {
    let (mut a, mut b) = (a.into_iter().peekable(), b.into_iter().peekable());
    std::iter::from_fn(move || match (a.peek(), b.peek()) {
        (Some(x), Some(y)) if x <= y => a.next(),
        (Some(_), Some(_)) | (None, Some(_)) => b.next(),
        (Some(_), None) => a.next(),
        (None, None) => None,
    })
}

fn main() {
    println!("windows of 3: {:?}", (1..=6).windowed(3).collect::<Vec<_>>());
    println!("window larger than the input: {:?}", "ab".chars().windowed(3).next());
    println!("size hints: {:?} {:?}", (0..10).windowed(4).size_hint(), (0..2).windowed(4).size_hint());
    let moving: Vec<f64> = [3.0, 5.0, 4.0, 9.0, 11.0, 2.0].into_iter().windowed(2).map(|w| w.iter().sum::<f64>() / 2.0).collect();
    println!("moving average: {moving:?}");

    let text = "aaabccddddde";
    let encoded = text.chars().chunk_by(|c| *c).map(|(c, group)| format!("{c}{}", group.len())).joined("");
    println!("run lengths of {text}: {encoded}");
    let by_sign: Vec<(bool, Vec<i32>)> = vec![3, 8, -1, -5, 2, 0, -7].into_iter().chunk_by(|n| *n >= 0).collect();
    println!("by sign: {by_sign:?}");
    let words = ["apple", "avocado", "banana", "blueberry", "cherry", "apricot"];
    for (letter, group) in words.iter().chunk_by(|w| w.as_bytes()[0] as char) {
        println!("  {letter}: {}", group.iter().joined(", "));
    }

    println!("interleave: {}", (1..=3).interleave([10, 20, 30, 40, 50]).joined(" "));
    println!("interleave strs: {}", "ace".chars().interleave("bdf".chars()).collect::<String>());
    println!("running sums: {:?}", (1..=8).running(0, |acc, n| acc + n).collect::<Vec<_>>());
    println!("running max: {:?}", [3, 1, 4, 1, 5, 9, 2, 6].iter().running(i32::MIN, |m, &n| (*m).max(n)).collect::<Vec<_>>());
    let balance: Vec<String> = [100.0, -25.5, -80.0, 10.25].into_iter().running(0.0, |b: &f64, d: f64| b + d).map(|b| format!("{b:.2}")).collect();
    println!("balance: {balance:?}");

    println!("strided: {:?} back: {:?}", (0..10).strided(3).collect::<Vec<_>>(), (0..10).strided(3).rev().collect::<Vec<_>>());
    println!("strided 11: {:?} back: {:?}", (0..11).strided(4).collect::<Vec<_>>(), (0..11).strided(4).rev().collect::<Vec<_>>());
    println!("counts: {:?}", "mississippi".chars().counts());
    println!("min_max: {:?} {:?} {:?}", [4.5, -2.0, 9.25, 0.0].into_iter().min_max(), std::iter::empty::<u8>().min_max(), ["pear", "apple", "zucchini"].into_iter().min_max());

    println!("primes: {}", primes().take(15).joined(" "));
    println!("prime gaps: {:?}", primes().windowed(2).map(|w| w[1] - w[0]).take(12).collect::<Vec<_>>());
    println!("first prime above 10000: {:?}", primes().find(|&p| p > 10_000));
    println!("collatz(27): {} steps, peak {:?}", collatz(27).count() - 1, collatz(27).max());
    let longest = (1..3000u64).map(|n| (collatz(n).count(), n)).max().unwrap();
    println!("longest chain below 3000 starts at {} ({} numbers)", longest.1, longest.0);
    println!("digits: {:?} reversed {:?} len {} sum {}", digits(90210).collect::<Vec<_>>(), digits(90210).rev().collect::<Vec<_>>(), digits(90210).len(), digits(90210).map(u32::from).sum::<u32>());
    let palindromes = (10..200u64).filter(|&n| digits(n).eq(digits(n).rev())).count();
    println!("{palindromes} palindromes between 10 and 200");
    let (a, b) = (vec![1, 4, 4, 9, 12], vec![2, 4, 10, 11, 13, 20]);
    println!("merged: {:?}", merge_sorted(&a, &b).collect::<Vec<_>>());
    println!("merged with empty: {:?}", merge_sorted(&a, &Vec::new()).copied().sum::<i32>());

    let parsed = "4 8 15 16 23 42".split(' ').map(str::parse::<u8>).try_collect_vec();
    println!("{parsed:?}");
    match "4 8 fifteen 16 300".split(' ').map(|s| s.parse::<u8>()).try_collect_vec() {
        Ok(v) => println!("{v:?}"),
        Err((index, e)) => println!("item {index}: {e}"),
    }
    let mut fused = (1..=3).running(1u64, |acc, n| acc * n).fuse();
    println!("{:?}", [fused.next(), fused.next(), fused.next(), fused.next(), fused.next()]);
    let lazy = (1..).map(|n: u64| n * n).windowed(2).map(|w| w[1] - w[0]).chunk_by(|d| d % 4).take(3).collect::<Vec<_>>();
    println!("lazy on an endless input: {lazy:?}");
    let _ = (0..3).windowed(0);
}
