// A ring buffer with a length fixed in its type, three kinds of iteration, and a moving average built on it.
use std::fmt::Debug;
use std::ops::Index;

#[derive(Debug, Clone)]
pub struct Ring<T, const N: usize> {
    items: [Option<T>; N],
    start: usize,
    len: usize,
}

pub struct Iter<'a, T, const N: usize> {
    ring: &'a Ring<T, N>,
    front: usize,
    back: usize,
}

impl<'a, T, const N: usize> Iterator for Iter<'a, T, N> {
    type Item = &'a T;
    fn next(&mut self) -> Option<&'a T> {
        if self.front == self.back {
            return None;
        }
        self.front += 1;
        self.ring.get(self.front - 1)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.back - self.front;
        (n, Some(n))
    }
}

impl<T, const N: usize> DoubleEndedIterator for Iter<'_, T, N> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.front == self.back {
            return None;
        }
        self.back -= 1;
        self.ring.get(self.back)
    }
}

impl<T, const N: usize> ExactSizeIterator for Iter<'_, T, N> {}

pub struct IntoIter<T, const N: usize>(Ring<T, N>);

impl<T, const N: usize> Iterator for IntoIter<T, N> {
    type Item = T;
    fn next(&mut self) -> Option<T> {
        self.0.pop_front()
    }
}

impl<T, const N: usize> Default for Ring<T, N> {
    fn default() -> Self {
        Ring { items: std::array::from_fn(|_| None), start: 0, len: 0 }
    }
}

impl<T, const N: usize> Ring<T, N> {
    pub const CAPACITY: usize = N;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_full(&self) -> bool {
        self.len == N
    }

    /// Adds at the end; when the buffer is full the oldest item makes room and is returned.
    pub fn push(&mut self, item: T) -> Option<T> {
        if N == 0 {
            return Some(item);
        }
        let at = (self.start + self.len) % N;
        let old = self.items[at].replace(item);
        if self.len == N {
            self.start = (self.start + 1) % N;
        } else {
            self.len += 1;
        }
        old
    }

    pub fn try_push(&mut self, item: T) -> Result<(), T> {
        if self.is_full() {
            return Err(item);
        }
        self.push(item);
        Ok(())
    }

    pub fn pop_front(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        let item = self.items[self.start].take();
        self.start = (self.start + 1) % N;
        self.len -= 1;
        item
    }

    pub fn pop_back(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        self.items[(self.start + self.len) % N].take()
    }

    pub fn get(&self, i: usize) -> Option<&T> {
        if i < self.len { self.items[(self.start + i) % N].as_ref() } else { None }
    }

    pub fn get_mut(&mut self, i: usize) -> Option<&mut T> {
        if i < self.len { self.items[(self.start + i) % N].as_mut() } else { None }
    }

    pub fn iter(&self) -> Iter<'_, T, N> {
        Iter { ring: self, front: 0, back: self.len }
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        let (start, len) = (self.start, self.len);
        let (tail, head) = self.items.split_at_mut(start);
        head.iter_mut().chain(tail.iter_mut()).take(len).filter_map(Option::as_mut)
    }

    pub fn clear(&mut self) {
        while self.pop_front().is_some() {}
    }

    pub fn to_array_padded(&self, fill: T) -> [T; N]
    where
        T: Clone,
    {
        std::array::from_fn(|i| self.get(i).cloned().unwrap_or_else(|| fill.clone()))
    }
}

impl<T, const N: usize> Index<usize> for Ring<T, N> {
    type Output = T;
    fn index(&self, i: usize) -> &T {
        self.get(i).unwrap_or_else(|| panic!("index {i} is outside a ring of {} items", self.len))
    }
}

impl<T, const N: usize> IntoIterator for Ring<T, N> {
    type Item = T;
    type IntoIter = IntoIter<T, N>;
    fn into_iter(self) -> IntoIter<T, N> {
        IntoIter(self)
    }
}

impl<'a, T, const N: usize> IntoIterator for &'a Ring<T, N> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T, N>;
    fn into_iter(self) -> Iter<'a, T, N> {
        self.iter()
    }
}

impl<T, const N: usize> Extend<T> for Ring<T, N> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        for item in iter {
            self.push(item);
        }
    }
}

impl<T: PartialEq, const N: usize, const M: usize> PartialEq<[T; M]> for Ring<T, N> {
    fn eq(&self, other: &[T; M]) -> bool {
        self.len == M && self.iter().zip(other).all(|(a, b)| a == b)
    }
}

struct MovingAverage<const N: usize> {
    window: Ring<f64, N>,
    sum: f64,
}

impl<const N: usize> MovingAverage<N> {
    fn new() -> Self {
        MovingAverage { window: Ring::new(), sum: 0.0 }
    }
    fn add(&mut self, value: f64) -> Option<f64> {
        self.sum += value;
        if let Some(old) = self.window.push(value) {
            self.sum -= old;
        }
        self.window.is_full().then(|| self.sum / N as f64)
    }
}

fn show<T: Debug, const N: usize>(ring: &Ring<T, N>) -> String {
    format!("{:?} ({}/{})", ring.iter().collect::<Vec<_>>(), ring.len(), Ring::<T, N>::CAPACITY)
}

fn main() {
    let mut ring: Ring<u32, 4> = Ring::new();
    for n in 1..=3 {
        assert_eq!(ring.push(n * 10), None);
    }
    println!("{}", show(&ring));
    println!("try 40: {:?}, try 50: {:?}", ring.try_push(40), ring.try_push(50));
    println!("push 50 drops {:?}, push 60 drops {:?}: {}", ring.push(50), ring.push(60), show(&ring));
    println!("front {:?} back {:?}: {}", ring.pop_front(), ring.pop_back(), show(&ring));
    ring.extend([7, 8, 9]);
    println!("after extend: {} first {} last {}", show(&ring), ring[0], ring[ring.len() - 1]);
    for item in ring.iter_mut() {
        *item += 100;
    }
    if let Some(second) = ring.get_mut(1) {
        *second = 0;
    }
    println!("changed: {}; reversed {:?}; ends {:?}", show(&ring), ring.iter().rev().collect::<Vec<_>>(), (ring.iter().next(), ring.iter().next_back()));
    println!("equal to an array: {} {}", ring == [150, 0, 108, 109], ring == [150, 0]);
    let mut it = ring.iter();
    it.next();
    it.next_back();
    println!("middle {:?} of {}", it.collect::<Vec<_>>(), ring.iter().len());
    let total: u32 = (&ring).into_iter().sum();
    let owned: Vec<String> = ring.clone().into_iter().map(|n| n.to_string()).collect();
    println!("sum {total}, owned {owned:?}, padded {:?}", { ring.pop_back(); ring.to_array_padded(1) });
    ring.clear();
    println!("cleared: {} {:?} {:?}", show(&ring), ring.pop_front(), ring.get(0));

    let mut names: Ring<String, 2> = Ring::new();
    let dropped: Vec<String> = ["ann", "bob", "cy", "dee", "eve"].iter().filter_map(|n| names.push(n.to_string())).collect();
    println!("{} dropped {dropped:?}", show(&names));
    let mut none: Ring<u8, 0> = Ring::new();
    println!("{:?} {:?} {}", none.push(1), none.pop_front(), show(&none));

    let prices = [10.0, 11.0, 12.5, 12.0, 13.5, 15.0, 14.0, 13.0, 16.5, 18.0];
    let mut average = MovingAverage::<3>::new();
    let smooth: Vec<String> = prices.iter().map(|&p| average.add(p).map_or("-".to_string(), |a| format!("{a:.2}"))).collect();
    println!("moving average of 3: {}", smooth.join(" "));
    let mut wide = MovingAverage::<8>::new();
    println!("of 8: {:?}", prices.iter().filter_map(|&p| wide.add(p)).collect::<Vec<_>>());
    println!("{}", ring[2]);
}
