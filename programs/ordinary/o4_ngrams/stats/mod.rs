//! Counting things of any type that can be hashed.
pub mod markov;

use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Add;

#[derive(Debug, Clone)]
pub struct Counter<T> {
    counts: HashMap<T, usize>,
    /// The order of first sight, so that equal counts come out the same way on every run.
    order: Vec<T>,
}

#[derive(Debug, PartialEq)]
pub struct Ranked<T> {
    pub rank: usize,
    pub item: T,
    pub count: usize,
    pub share: f64,
}

impl<T: Hash + Eq + Clone> Counter<T> {
    pub fn new() -> Self {
        Counter { counts: HashMap::new(), order: Vec::new() }
    }
    pub fn tally(&mut self, item: T, times: usize) {
        match self.counts.get_mut(&item) {
            Some(n) => *n += times,
            None => {
                self.order.push(item.clone());
                self.counts.insert(item, times);
            }
        }
    }
    pub fn get(&self, item: &T) -> usize {
        self.counts.get(item).copied().unwrap_or(0)
    }
    pub fn len(&self) -> usize {
        self.order.len()
    }
    pub fn total(&self) -> usize {
        self.counts.values().sum()
    }
    pub fn iter(&self) -> impl Iterator<Item = (&T, usize)> + '_ {
        self.order.iter().map(|item| (item, self.counts[item]))
    }
    pub fn with_count(&self, count: usize) -> impl Iterator<Item = &T> + '_ {
        self.iter().filter(move |(_, n)| *n == count).map(|(item, _)| item)
    }
    pub fn top(&self, most: usize) -> Vec<Ranked<T>> {
        let total = self.total() as f64;
        let mut all: Vec<(usize, &T, usize)> = self.iter().enumerate().map(|(seen, (item, n))| (seen, item, n)).collect();
        all.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
        all.into_iter().take(most).enumerate().map(|(i, (_, item, count))| Ranked { rank: i + 1, item: item.clone(), count, share: count as f64 / total }).collect()
    }
}

impl<T: Hash + Eq + Clone> Default for Counter<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Hash + Eq + Clone> FromIterator<T> for Counter<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        let mut counter = Counter::new();
        items.into_iter().for_each(|item| counter.tally(item, 1));
        counter
    }
}

impl<T: Hash + Eq + Clone> FromIterator<(T, usize)> for Counter<T> {
    fn from_iter<I: IntoIterator<Item = (T, usize)>>(items: I) -> Self {
        let mut counter = Counter::new();
        items.into_iter().for_each(|(item, n)| counter.tally(item, n));
        counter
    }
}

impl<T: Hash + Eq + Clone> Add for Counter<T> {
    type Output = Counter<T>;
    fn add(mut self, other: Counter<T>) -> Counter<T> {
        for (item, n) in other.iter() {
            self.tally(item.clone(), n);
        }
        self
    }
}
