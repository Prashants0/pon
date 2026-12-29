//! Lists for the time of one function, whose memory the next one on the same thread uses again: asking for it
//! took a sixth of the front end's time. Only empty lists are put aside, so nothing gets from one function to
//! another.
use std::ops::{Deref, DerefMut};

/// What such lists are of. See `reused`.
pub trait Reused: Sized + 'static {
    /// Do something with the lists of this type that nobody uses now. None when the thread ends.
    fn aside<R>(f: impl FnOnce(&mut Vec<Vec<Self>>) -> R) -> Option<R>;
}
macro_rules! reused { ($($t:ty),*) => { $(impl crate::list::Reused for $t {
    fn aside<R>(f: impl FnOnce(&mut Vec<Vec<$t>>) -> R) -> Option<R> {
        thread_local! { static ASIDE: std::cell::RefCell<Vec<Vec<$t>>> = const { std::cell::RefCell::new(vec![]) } }
        ASIDE.try_with(|a| f(&mut a.borrow_mut())).ok()
    }
})* } }
pub(crate) use reused;
reused!(u32, u64, std::cell::Cell<u32>);

/// How many lists of a type are put aside at most, and how large each may be, so that a huge function does not hold its memory
/// for ever.
const MOST: usize = 32;
const LARGEST: usize = 1 << 20;

pub struct List<T: Reused>(Vec<T>);
impl<T: Reused> List<T> {
    pub fn with_room(count: usize) -> Self {
        let mut l = T::aside(Vec::pop).flatten().unwrap_or_default();
        l.reserve(count);
        List(l)
    }
    /// What is in it, in memory of just that size, to be kept for longer.
    pub fn exact(mut self) -> Vec<T> { let mut l = Vec::with_capacity(self.len()); l.append(&mut self.0); l }
}
impl<T: Reused + Clone> List<T> {
    pub fn filled(with: T, count: usize) -> Self {
        let mut l = List::with_room(count);
        l.resize(count, with);
        l
    }
}
impl<T: Reused> Drop for List<T> {
    fn drop(&mut self) {
        if self.0.capacity() == 0 || self.0.capacity() * size_of::<T>() > LARGEST { return }
        self.0.clear();
        let l = std::mem::take(&mut self.0);
        T::aside(|a| if a.len() < MOST { a.push(l) });
    }
}
/// This one asks for memory only when something is put into it.
impl<T: Reused> Default for List<T> { fn default() -> Self { List(vec![]) } }
impl<T: Reused + Clone> Clone for List<T> {
    fn clone(&self) -> Self { let mut l = List::with_room(self.len()); l.extend_from_slice(self); l }
}
impl<T: Reused> Deref for List<T> { type Target = Vec<T>; #[inline(always)] fn deref(&self) -> &Vec<T> { &self.0 } }
impl<T: Reused> DerefMut for List<T> { #[inline(always)] fn deref_mut(&mut self) -> &mut Vec<T> { &mut self.0 } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memory_comes_back_empty() {
        let mut a: List<u64> = List::with_room(100);
        a.extend([1, 2, 3]);
        let (at, b) = (a.as_ptr(), a.clone());
        drop(a);
        let c: List<u64> = List::with_room(10);
        assert!(c.as_ptr() == at && c.is_empty() && *b == [1, 2, 3]);
        assert_eq!(*List::filled(7u64, 3), [7, 7, 7]);
    }
}
