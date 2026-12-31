// Own iterator adaptors as an extension trait: pairs, runs of equal keys, running sums, every n-th, interleaving.
use std::collections::VecDeque;
use std::iter::{FusedIterator, Peekable};

struct Pairs<I: Iterator> {
    inner: I,
    last: Option<I::Item>,
}

impl<I: Iterator> Iterator for Pairs<I>
where
    I::Item: Clone,
{
    type Item = (I::Item, I::Item);
    fn next(&mut self) -> Option<Self::Item> {
        if self.last.is_none() {
            self.last = Some(self.inner.next()?);
        }
        let next = self.inner.next()?;
        let previous = self.last.replace(next.clone())?;
        Some((previous, next))
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let (low, high) = self.inner.size_hint();
        let cut = if self.last.is_some() { 0 } else { 1 };
        (low.saturating_sub(cut), high.map(|h| h.saturating_sub(cut)))
    }
}

struct Runs<I: Iterator, K, F> {
    inner: Peekable<I>,
    key: F,
    _key: std::marker::PhantomData<K>,
}

impl<I: Iterator, K: PartialEq, F: FnMut(&I::Item) -> K> Iterator for Runs<I, K, F> {
    type Item = (K, Vec<I::Item>);
    fn next(&mut self) -> Option<Self::Item> {
        let first = self.inner.next()?;
        let key = (self.key)(&first);
        let mut run = vec![first];
        while let Some(next) = self.inner.next_if(|x| (self.key)(x) == key) {
            run.push(next);
        }
        Some((key, run))
    }
}

struct Scanned<I, A, F> {
    inner: I,
    acc: A,
    step: F,
}

impl<I: Iterator, A: Clone, F: FnMut(&A, I::Item) -> A> Iterator for Scanned<I, A, F> {
    type Item = A;
    fn next(&mut self) -> Option<A> {
        let item = self.inner.next()?;
        self.acc = (self.step)(&self.acc, item);
        Some(self.acc.clone())
    }
}

struct Window<I: Iterator> {
    inner: I,
    size: usize,
    held: VecDeque<I::Item>,
}

impl<I: Iterator> Iterator for Window<I>
where
    I::Item: Clone,
{
    type Item = Vec<I::Item>;
    fn next(&mut self) -> Option<Vec<I::Item>> {
        while self.held.len() < self.size {
            self.held.push_back(self.inner.next()?);
        }
        let out: Vec<I::Item> = self.held.iter().cloned().collect();
        self.held.pop_front();
        Some(out)
    }
}

struct Interleave<A, B> {
    a: A,
    b: B,
    from_b: bool,
}

impl<A: Iterator, B: Iterator<Item = A::Item>> Iterator for Interleave<A, B> {
    type Item = A::Item;
    fn next(&mut self) -> Option<A::Item> {
        self.from_b = !self.from_b;
        if self.from_b { self.a.next().or_else(|| self.b.next()) } else { self.b.next().or_else(|| self.a.next()) }
    }
}

struct Dedup<I: Iterator> {
    inner: Peekable<I>,
}

impl<I: Iterator> Iterator for Dedup<I>
where
    I::Item: PartialEq,
{
    type Item = (I::Item, usize);
    fn next(&mut self) -> Option<(I::Item, usize)> {
        let item = self.inner.next()?;
        let mut count = 1;
        while self.inner.next_if_eq(&item).is_some() {
            count += 1;
        }
        Some((item, count))
    }
}

impl<I: Iterator> FusedIterator for Dedup<I> where I::Item: PartialEq {}

trait More: Iterator + Sized {
    fn pairs(self) -> Pairs<Self>
    where
        Self::Item: Clone,
    {
        Pairs { inner: self, last: None }
    }
    fn runs_by<K: PartialEq, F: FnMut(&Self::Item) -> K>(self, key: F) -> Runs<Self, K, F> {
        Runs { inner: self.peekable(), key, _key: std::marker::PhantomData }
    }
    fn running<A: Clone, F: FnMut(&A, Self::Item) -> A>(self, start: A, step: F) -> Scanned<Self, A, F> {
        Scanned { inner: self, acc: start, step }
    }
    fn windows_of(self, size: usize) -> Window<Self>
    where
        Self::Item: Clone,
    {
        assert!(size > 0, "a window needs a size");
        Window { inner: self, size, held: VecDeque::with_capacity(size) }
    }
    fn interleave<B: IntoIterator<Item = Self::Item>>(self, other: B) -> Interleave<Self, B::IntoIter> {
        Interleave { a: self, b: other.into_iter(), from_b: false }
    }
    fn counted(self) -> Dedup<Self>
    where
        Self::Item: PartialEq,
    {
        Dedup { inner: self.peekable() }
    }
    fn min_max(mut self) -> Option<(Self::Item, Self::Item)>
    where
        Self::Item: PartialOrd + Clone,
    {
        let first = self.next()?;
        Some(self.fold((first.clone(), first), |(lo, hi), x| {
            if x < lo { (x, hi) } else if x > hi { (lo, x) } else { (lo, hi) }
        }))
    }
}

impl<I: Iterator> More for I {}

fn run_length(text: &str) -> String {
    text.chars().counted().map(|(c, n)| if n == 1 { c.to_string() } else { format!("{n}{c}") }).collect()
}

fn main() {
    let temps = [12.5, 13.0, 12.0, 15.5, 15.5, 11.0, 18.25];
    println!("{:?}", temps.iter().pairs().map(|(a, b)| b - a).collect::<Vec<_>>());
    println!("rising: {}", temps.iter().pairs().filter(|(a, b)| b > a).count());
    println!("{:?} {:?}", (0..1).pairs().size_hint(), (0..10).pairs().size_hint());
    println!("{:?}", "one".chars().pairs().collect::<Vec<_>>());
    println!("{:?}", std::iter::empty::<u8>().pairs().next());

    let words = ["apple", "avocado", "banana", "blueberry", "bean", "cherry", "apricot"];
    for (letter, run) in words.iter().runs_by(|w| w.as_bytes()[0] as char) {
        println!("{letter}: {run:?}");
    }
    let signs: Vec<(bool, usize)> = [3, 1, -4, -1, 5, 9, -2, 6].iter().runs_by(|n| **n >= 0).map(|(k, r)| (k, r.len())).collect();
    println!("{signs:?}");

    println!("{:?}", (1..=10).running(0, |sum, x| sum + x).collect::<Vec<i32>>());
    println!("{:?}", "a-b-c".split('-').running(String::new(), |all, s| format!("{all}/{s}")).collect::<Vec<_>>());
    let balances: Vec<i64> = [100, -30, -90, 250, -5].into_iter().running(0i64, |b, change| (b + change).max(0)).collect();
    println!("{balances:?}");

    println!("{:?}", (1..=6).windows_of(3).map(|w| w.iter().sum::<i32>()).collect::<Vec<_>>());
    println!("{:?}", "abcd".chars().windows_of(2).map(String::from_iter).collect::<Vec<_>>());
    println!("{:?}", [1, 2].iter().windows_of(3).count());
    let smooth: Vec<String> = temps.iter().copied().windows_of(3).map(|w| format!("{:.2}", w.iter().sum::<f64>() / 3.0)).collect();
    println!("{smooth:?}");

    println!("{:?}", [1, 3, 5].into_iter().interleave([2, 4, 6, 8, 10]).collect::<Vec<_>>());
    println!("{:?}", "abcdef".chars().interleave("12".chars()).collect::<String>());
    println!("{:?}", (0..3).interleave(10..13).interleave(vec![100; 2]).collect::<Vec<_>>());

    for text in ["aaabccdddd", "", "abc", "zzzzzzzzzzzz", "ééèè🦀🦀🦀"] {
        println!("{text:?} -> {:?}", run_length(text));
    }
    let mut it = [1, 1, 2].iter().counted();
    println!("{:?} {:?} {:?} {:?}", it.next(), it.next(), it.next(), it.next());

    println!("{:?} {:?} {:?}", temps.iter().copied().min_max(), words.iter().min_max(), Vec::<i32>::new().into_iter().min_max());
    let longest = words.iter().runs_by(|w| w.len() > 5).filter(|(long, _)| *long).map(|(_, run)| run).max_by_key(Vec::len);
    println!("{longest:?}");
    let total: usize = (1..=20).filter(|n| n % 3 != 0).windows_of(4).pairs().map(|(a, b)| a.iter().zip(&b).filter(|(x, y)| x == y).count()).sum();
    println!("{total}");
}
