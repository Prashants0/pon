// Types with a lifetime, a type and a number.
use std::fmt::Debug;
struct W<'a, T, const N: usize> { of: &'a [T] }
struct G<'a, T: Debug, const N: usize, const B: bool> { of: &'a mut [T; N] }
struct In<'a, 'b, T, const N: usize> { w: W<'a, T, N>, x: &'b str }
type Al<'a, T> = W<'a, T, 4>;
const SIX: usize = 6;
fn w<T, const N: usize>(s: &[T]) -> W<'_, T, N> { W { of: s } }
fn al<T>(s: &[T]) -> Al<'_, T> { W { of: s } }
fn six<T>(s: &[T]) -> W<'_, T, { SIX * 2 }> { W { of: s } }
fn six1<T>(s: &[T]) -> W<'_, T, SIX> { W { of: s } }
fn g<T: Debug, const N: usize>(of: &mut [T; N]) -> G<'_, T, N, true> { G { of } }
fn both<'a, 'b, T, const N: usize>(s: &'a [T], x: &'b str) -> In<'a, 'b, T, N> { In { w: w(s), x } }
impl<'a, T: Clone, const N: usize> W<'a, T, N> { fn first(&self) -> Option<&'a T> { self.of.get(N) } fn longer<const M: usize>(self) -> W<'a, T, M> { W { of: self.of } } }
impl<'a, T, const N: usize> Iterator for W<'a, T, N> { type Item = &'a [T]; fn next(&mut self) -> Option<&'a [T]> { if self.of.len() < N { return None } let (a, b) = self.of.split_at(N); self.of = b; Some(a) } }
impl<T: Debug, const N: usize, const B: bool> G<'_, T, N, B> { fn show(&self) -> String { format!("{:?} {B} {N}", self.of) } }
fn boxed<'a, T: Debug, const N: usize>(s: &'a [T]) -> Box<dyn Iterator<Item = &'a [T]> + 'a> { Box::new(w::<T, N>(s)) }
fn main() {
    let v = vec![1, 2, 3, 4, 5, 6, 7];
    println!("{:?} {:?}", w::<_, 3>(&v).collect::<Vec<_>>(), al(&v).collect::<Vec<_>>());
    println!("{:?} {:?}", w::<_, 3>(&v).first(), w::<_, 3>(&v).longer::<5>().first());
    println!("{} {}", six(&v).count(), six1(&v).count());
    let mut a = [1, 2]; println!("{}", g(&mut a).show());
    let i = both::<_, 2>(&v, "x"); println!("{} {}", i.x, i.w.count());
    println!("{:?}", boxed::<_, 3>(&v).last());
}
