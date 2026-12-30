// Typical: parts of a game by their type.
use std::any::Any;
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::marker::PhantomData;
use std::num::{NonZeroU32, Wrapping, ParseIntError};
use std::ops::{ControlFlow, Deref, DerefMut, RangeInclusive, Bound, RangeBounds};
use std::rc::Rc;
use std::cell::{Cell, OnceCell};
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Id<T> { n: u32, _p: PhantomData<fn() -> T> }
#[derive(Debug, PartialEq)] struct Entity;
trait Component: Any + Debug { fn as_any(&self) -> &dyn Any; fn as_any_mut(&mut self) -> &mut dyn Any; fn update(&mut self, dt: f32) { let _ = dt; } }
#[derive(Debug, PartialEq)] struct Pos(f32, f32);
#[derive(Debug, PartialEq)] struct Hp { cur: i32, max: NonZeroU32 }
impl Component for Pos { fn as_any(&self) -> &dyn Any { self } fn as_any_mut(&mut self) -> &mut dyn Any { self } fn update(&mut self, dt: f32) { self.0 += dt; } }
impl Component for Hp { fn as_any(&self) -> &dyn Any { self } fn as_any_mut(&mut self) -> &mut dyn Any { self } }
#[derive(Default)] struct World { comps: BTreeMap<u32, Vec<Box<dyn Component>>> }
impl World {
    fn get<T: Component>(&self, id: u32) -> Option<&T> { self.comps.get(&id)?.iter().find_map(|c| c.as_any().downcast_ref::<T>()) }
    fn get_mut<T: Component>(&mut self, id: u32) -> Option<&mut T> { self.comps.get_mut(&id)?.iter_mut().find_map(|c| c.as_any_mut().downcast_mut::<T>()) }
}
struct Guard<'a, T: Debug> { v: &'a mut T, log: &'a Cell<u32> }
impl<T: Debug> Deref for Guard<'_, T> { type Target = T; fn deref(&self) -> &T { self.v } }
impl<T: Debug> DerefMut for Guard<'_, T> { fn deref_mut(&mut self) -> &mut T { self.log.set(self.log.get() + 1); self.v } }
impl<T: Debug> Drop for Guard<'_, T> { fn drop(&mut self) { println!("release {:?} after {}", self.v, self.log.get()) } }
fn slice<'a, R: RangeBounds<usize>>(s: &'a [i32], r: R) -> &'a [i32] {
    let a = match r.start_bound() { Bound::Included(&n) => n, Bound::Excluded(&n) => n + 1, Bound::Unbounded => 0 };
    let b = match r.end_bound() { Bound::Included(&n) => n + 1, Bound::Excluded(&n) => n, Bound::Unbounded => s.len() };
    &s[a..b.min(s.len())]
}
fn parse_range(s: &str) -> Result<RangeInclusive<i32>, ParseIntError> { let (a, b) = s.split_once("..=").unwrap_or((s, s)); Ok(a.parse()?..=b.parse()?) }
struct Fib { a: Wrapping<u8>, b: Wrapping<u8> }
impl Iterator for Fib { type Item = u8; fn next(&mut self) -> Option<u8> { let r = self.a; (self.a, self.b) = (self.b, self.a + self.b); Some(r.0) } }
trait Ext: Iterator { fn every(self, n: usize) -> Every<Self> where Self: Sized { Every { it: self, n } } fn counts(self) -> BTreeMap<Self::Item, usize> where Self: Sized, Self::Item: Ord { self.fold(BTreeMap::new(), |mut m, x| { *m.entry(x).or_insert(0) += 1; m }) } }
impl<I: Iterator> Ext for I {}
struct Every<I> { it: I, n: usize }
impl<I: Iterator> Iterator for Every<I> { type Item = I::Item; fn next(&mut self) -> Option<I::Item> { let x = self.it.next(); if self.n > 1 { self.it.nth(self.n - 2); } x } }
struct Lazy { c: OnceCell<Vec<u64>> }
impl Lazy { fn sq(&self) -> &[u64] { self.c.get_or_init(|| { println!("init"); (1..=5u64).map(|x| x.pow(2)).collect() }) } }
enum State { Idle, Run { left: u32 }, Done(Result<String, String>) }
impl State { fn step(self) -> State { match self { State::Idle => State::Run { left: 2 }, State::Run { left: 0 } => State::Done(Ok("fin".into())), State::Run { left: left @ 1..=5 } => State::Run { left: left - 1 }, State::Run { .. } => State::Done(Err("long".into())), d @ State::Done(_) => d } } }
const fn gcd(a: u32, b: u32) -> u32 { if b == 0 { a } else { gcd(b, a % b) } }
static TABLE: [u32; 4] = { let mut t = [0; 4]; let mut i = 0; while i < 4 { t[i] = gcd(12, 8 + i as u32 * 2); i += 1 } t };
fn apply(fs: &[(&str, fn(f64) -> f64)], x: f64) { for (n, f) in fs { print!("{n}={:.3} ", f(x)) } println!() }
fn compose<A, B, C>(f: impl Fn(A) -> B, g: impl Fn(B) -> C) -> impl Fn(A) -> C { move |x| g(f(x)) }
fn main() {
    let mut w = World::default();
    w.comps.entry(7).or_default().extend([Box::new(Pos(1.0, 2.0)) as Box<dyn Component>, Box::new(Hp { cur: 5, max: NonZeroU32::new(9).unwrap() })]);
    w.comps.values_mut().flatten().for_each(|c| c.update(0.5));
    if let Some(h) = w.get_mut::<Hp>(7) { h.cur -= 2; }
    println!("{:?} {:?} {:?}", w.get::<Pos>(7), w.get::<Hp>(7), w.get::<Hp>(1));
    let id: Id<Entity> = Id { n: 3, _p: PhantomData }; println!("{:?} {}", id, id == Id { n: 3, _p: PhantomData });
    let log = Cell::new(0); let mut v = vec![3, 1, 2]; { let mut g = Guard { v: &mut v, log: &log }; g.sort(); g.push(9); println!("{}", g.len()); }
    println!("{:?} {:?} {:?} {:?}", slice(&v, 1..), slice(&v, ..=1), slice(&v, ..), slice(&v, (Bound::Excluded(0), Bound::Unbounded)));
    println!("{:?} {:?} {:?}", parse_range("3..=7").map(|r| r.sum::<i32>()), parse_range("4").map(|r| r.contains(&4)), parse_range("a..=1"));
    println!("{:?} {:?}", Fib { a: Wrapping(0), b: Wrapping(1) }.every(3).take(6).collect::<Vec<_>>(), "mississippi".chars().counts());
    let l = Lazy { c: OnceCell::new() }; println!("{} {:?}", l.sq().len(), l.sq().last());
    let mut s = State::Idle; let mut n = 0; let r = loop { s = s.step(); n += 1; if let State::Done(r) = s { break r } }; println!("{r:?} {n}");
    println!("{TABLE:?}"); apply(&[("sin", f64::sin), ("sq", |x| x * x), ("neg", std::ops::Neg::neg)], 0.5);
    let f = compose(|x: i32| x + 1, |y| format!("<{y}>")); println!("{}", f(4));
    let r = (1..).try_for_each(|x| if x * x > 50 { ControlFlow::Break(x) } else { ControlFlow::Continue(()) }); println!("{r:?}");
    let any: Vec<Box<dyn Any>> = vec![Box::new(1i32), Box::new("s"), Box::new(String::from("t")), Box::new(Rc::new(2u8))];
    for a in &any { println!("{}", if let Some(n) = a.downcast_ref::<i32>() { format!("i32 {n}") } else if let Some(s) = a.downcast_ref::<&str>() { format!("str {s}") } else if a.is::<String>() { "String".into() } else { "?".to_string() }) }
    let nested = vec![Some(vec![1, 2]), None, Some(vec![3])]; println!("{:?} {:?}", nested.iter().flatten().flatten().collect::<Vec<_>>(), nested.iter().map(|o| o.as_deref().map_or(0, <[i32]>::len)).rev().collect::<Vec<_>>());
    let mut arr = [[0u8; 3]; 2]; arr[1][2] = 7; for (r, row) in arr.iter_mut().enumerate() { for c in row.iter_mut().skip(r) { *c += 1 } } println!("{arr:?} {:?}", arr.concat().iter().position(|x| *x == 8));
    println!("{:>+8.2}|{:<08.3}|{:^#12b}|{:e}|{:?}|{:5}|{:<5}|", 3.14159, -2.5, 5, 1234.5, 1e21, true, 'c');
}
