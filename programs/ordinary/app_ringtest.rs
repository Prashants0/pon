//! A ring buffer with tests.
use std::ops::{Index, IndexMut};

#[derive(Debug, Clone)]
pub struct Ring<T, const N: usize> { slots: [Option<T>; N], start: usize, len: usize }

#[derive(Debug, PartialEq, Eq)]
pub struct Full<T>(pub T);

impl<T, const N: usize> Ring<T, N> {
    pub fn new() -> Self { Ring { slots: std::array::from_fn(|_| None), start: 0, len: 0 } }
    pub fn len(&self) -> usize { self.len }
    pub fn is_empty(&self) -> bool { self.len == 0 }
    pub fn is_full(&self) -> bool { self.len == N }
    pub fn push(&mut self, value: T) -> Result<(), Full<T>> {
        if self.is_full() { return Err(Full(value)); }
        self.slots[(self.start + self.len) % N] = Some(value);
        self.len += 1;
        Ok(())
    }
    /// Pushes and gives back what had to go.
    pub fn force(&mut self, value: T) -> Option<T> {
        let old = if self.is_full() { self.pop() } else { None };
        assert!(self.push(value).is_ok());
        old
    }
    pub fn pop(&mut self) -> Option<T> {
        let v = self.slots[self.start].take()?;
        self.start = (self.start + 1) % N;
        self.len -= 1;
        Some(v)
    }
    pub fn iter(&self) -> impl Iterator<Item = &T> + '_ { (0..self.len).map(|i| &self[i]) }
    pub fn drain(&mut self) -> impl Iterator<Item = T> + '_ { std::iter::from_fn(move || self.pop()) }
}
impl<T, const N: usize> Default for Ring<T, N> { fn default() -> Self { Self::new() } }
impl<T, const N: usize> Index<usize> for Ring<T, N> {
    type Output = T;
    fn index(&self, i: usize) -> &T { assert!(i < self.len, "index {i} out of {}", self.len); self.slots[(self.start + i) % N].as_ref().unwrap() }
}
impl<T, const N: usize> IndexMut<usize> for Ring<T, N> {
    fn index_mut(&mut self, i: usize) -> &mut T { let at = (self.start + i) % N; self.slots[at].as_mut().expect("empty slot") }
}
impl<T, const N: usize> Extend<T> for Ring<T, N> { fn extend<I: IntoIterator<Item = T>>(&mut self, it: I) { it.into_iter().for_each(|x| drop(self.force(x))) } }
impl<T: PartialEq, const N: usize, const M: usize> PartialEq<[T; M]> for Ring<T, N> { fn eq(&self, o: &[T; M]) -> bool { self.len == M && self.iter().zip(o).all(|(a, b)| a == b) } }

pub fn moving_average<const N: usize>(values: &[f64]) -> Vec<f64> {
    let mut ring = Ring::<f64, N>::new();
    values.iter().map(|&v| { ring.force(v); ring.iter().sum::<f64>() / ring.len() as f64 }).collect()
}

fn main() {
    let mut r: Ring<u8, 3> = Ring::default();
    r.extend(1..=5);
    println!("{:?} {} {:?}", r.iter().sum::<u8>(), r.len(), r.push(9));
    println!("{:?} {r:?}", moving_average::<2>(&[1.0, 2.0, 4.0]));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    fn filled() -> Ring<i32, 4> { let mut r = Ring::new(); r.extend(1..=6); r }

    #[test]
    fn keeps_order() {
        let mut r: Ring<&str, 3> = Ring::default();
        assert!(r.is_empty());
        for w in ["a", "b", "c"] { r.push(w).unwrap(); }
        assert_eq!(r.push("d"), Err(Full("d")));
        assert_eq!(r.pop(), Some("a"));
        r.push("d").unwrap();
        assert_eq!(r.iter().copied().collect::<String>(), "bcd");
    }
    #[test]
    fn overwrites_the_oldest() { let mut r = filled(); assert!(r == [3, 4, 5, 6]); assert_eq!(r.force(7), Some(3)); assert_eq!(r[3], 7); }
    #[test]
    fn changes_in_place() { let mut r = filled(); r[0] *= 10; assert_eq!(r, [30, 4, 5, 6]); }
    #[test]
    fn drains() { let mut r = filled(); assert_eq!(r.drain().take(2).collect::<Vec<_>>(), vec![3, 4]); assert_eq!(r.len(), 2); r.drain().for_each(drop); assert!(r.is_empty() && !r.is_full()); }
    #[test]
    fn drops_values() {
        let rc = Rc::new(5);
        let mut r: Ring<Rc<i32>, 2> = Ring::new();
        r.extend(std::iter::repeat_n(rc.clone(), 5));
        assert_eq!(Rc::strong_count(&rc), 3);
        drop(r);
        assert_eq!(Rc::strong_count(&rc), 1);
    }
    #[test]
    #[should_panic(expected = "index 4 out of 4")]
    fn index_out_of_range() { let _ = filled()[4]; }
    #[test]
    fn averages() -> Result<(), String> {
        let got = moving_average::<3>(&[3.0, 6.0, 9.0, 0.0]);
        if got == [3.0, 4.5, 6.0, 5.0] { Ok(()) } else { Err(format!("{got:?}")) }
    }
}
