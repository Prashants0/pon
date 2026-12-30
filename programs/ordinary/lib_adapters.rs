use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, LinkedList, VecDeque};
use std::fmt::{Debug, Display};
use std::iter::{self, FusedIterator, Peekable, Rev};
use std::rc::Rc;

struct Merge<A: Iterator, B: Iterator<Item = A::Item>> { a: Peekable<A>, b: Peekable<B> }
impl<A: Iterator, B: Iterator<Item = A::Item>> Iterator for Merge<A, B> where A::Item: PartialOrd { type Item = A::Item; fn next(&mut self) -> Option<A::Item> { match (self.a.peek(), self.b.peek()) { (Some(x), Some(y)) if y < x => self.b.next(), (Some(_), _) => self.a.next(), (None, _) => self.b.next() } } }
struct Batches<I: Iterator> { it: I, n: usize }
impl<I: Iterator> Iterator for Batches<I> { type Item = Vec<I::Item>; fn next(&mut self) -> Option<Vec<I::Item>> { let v: Vec<_> = self.it.by_ref().take(self.n).collect(); (!v.is_empty()).then_some(v) } fn size_hint(&self) -> (usize, Option<usize>) { let (a, b) = self.it.size_hint(); (a.div_ceil(self.n), b.map(|b| b.div_ceil(self.n))) } }
impl<I: ExactSizeIterator> ExactSizeIterator for Batches<I> {}
struct Permutations<T> { items: Vec<T>, state: Option<Vec<usize>> }
impl<T: Clone> Iterator for Permutations<T> {
    type Item = Vec<T>;
    fn next(&mut self) -> Option<Vec<T>> {
        let s = self.state.as_mut()?;
        let out = s.iter().map(|&i| self.items[i].clone()).collect();
        match s.windows(2).rposition(|w| w[0] < w[1]) { Some(i) => { let j = s.iter().rposition(|&x| x > s[i]).unwrap(); s.swap(i, j); s[i + 1..].reverse(); } None => self.state = None }
        Some(out)
    }
}
impl<T: Clone> FusedIterator for Permutations<T> {}
trait More: Iterator + Sized {
    fn merge<B: IntoIterator<Item = Self::Item>>(self, b: B) -> Merge<Self, B::IntoIter> { Merge { a: self.peekable(), b: b.into_iter().peekable() } }
    fn batches(self, n: usize) -> Batches<Self> { assert_ne!(n, 0); Batches { it: self, n } }
    fn between<'b>(self, sep: Self::Item) -> Box<dyn Iterator<Item = Self::Item> + 'b> where Self::Item: Clone + 'b, Self: 'b { let mut it = self.peekable(); let mut now = false; Box::new(iter::from_fn(move || { if now && it.peek().is_some() { now = false; Some(sep.clone()) } else { now = true; it.next() } })) }
    fn group<K: PartialEq, F: FnMut(&Self::Item) -> K>(self, mut key: F) -> Vec<(K, Vec<Self::Item>)> { self.fold(vec![], |mut all: Vec<(K, Vec<_>)>, x| { let k = key(&x); match all.last_mut() { Some((last, v)) if *last == k => v.push(x), _ => all.push((k, vec![x])) } all }) }
    fn min_max(mut self) -> Option<(Self::Item, Self::Item)> where Self::Item: Ord + Copy { let first = self.next()?; Some(self.fold((first, first), |(lo, hi), x| (lo.min(x), hi.max(x)))) }
    fn logged<'l>(self, name: &'l str, log: &'l RefCell<Vec<String>>) -> Box<dyn Iterator<Item = Self::Item> + 'l> where Self: 'l, Self::Item: Debug { Box::new(self.inspect(move |x| log.borrow_mut().push(format!("{name}{x:?}")))) }
}
impl<I: Iterator> More for I {}
struct Countdown(u32);
impl Iterator for Countdown { type Item = u32; fn next(&mut self) -> Option<u32> { self.0 = self.0.checked_sub(1)?; Some(self.0) } }
impl DoubleEndedIterator for Tree<'_> { fn next_back(&mut self) -> Option<i32> { self.0.pop_back().copied() } }
struct Tree<'a>(VecDeque<&'a i32>);
impl Iterator for Tree<'_> { type Item = i32; fn next(&mut self) -> Option<i32> { self.0.pop_front().copied() } }
fn clean(s: &str) -> Cow<'_, str> { if s.contains('\t') { s.replace('\t', " ").into() } else { s.into() } }
fn show<T: Display>(it: impl IntoIterator<Item = T>) -> String { it.into_iter().map(|x| format!("{x}")).between(",".into()).collect() }
fn boxed<'a>(kind: &str, xs: &'a [i32]) -> Box<dyn Iterator<Item = i32> + 'a> { match kind { "all" => Box::new(xs.iter().copied()), "back" => Box::new(xs.iter().rev().cloned()), "even" => Box::new(xs.iter().copied().filter(|x| x % 2 == 0)), _ => Box::new(iter::empty()) } }
fn compose<A, B, C>(f: impl Fn(A) -> B, g: impl Fn(B) -> C) -> impl Fn(A) -> C { move |x| g(f(x)) }

fn main() {
    println!("{}", show([1, 4, 9].into_iter().merge(vec![2, 3, 10, 11])));
    println!("{:?} {}", (1..=7).batches(3).collect::<Vec<_>>(), (0..10).batches(4).len());
    let mut p = Permutations { items: vec!['a', 'b', 'c'], state: Some(vec![0, 1, 2]) }; println!("{} {:?}", p.by_ref().map(|v| v.iter().collect::<String>()).collect::<Vec<_>>().join(" "), p.next());
    println!("{:?}", ["apple", "avocado", "bean", "cherry", "corn", "ant"].iter().group(|w| w.chars().next()));
    println!("{:?} {:?}", [3, 1, 4, 1, 5].iter().copied().min_max(), iter::empty::<u8>().min_max());
    let log = RefCell::new(vec![]); let n = (1..6).logged("a", &log).filter(|x| x % 2 == 1).logged("b", &log).skip(1).step_by(1).take(1).count(); println!("{n} {}", log.borrow().concat());
    for k in ["all", "back", "even", "none"] { println!("{k}: {}", show(boxed(k, &[1, 2, 3, 4]))) }
    let f = compose(|x: i32| x + 1, |x| format!("<{x}>")); println!("{}", compose(&f, |s| s.len())(99) + f(5).len());
    println!("{:?}", ["a\tb", "c"].map(clean).iter().map(|c| matches!(c, Cow::Borrowed(_))).collect::<Vec<_>>());
    println!("{:?} {:?}", Countdown(4).zip(Countdown(9).skip_while(|x| *x > 5)).collect::<Vec<_>>(), Countdown(3).cycle_n(2));
    let data = [5, 6, 7, 8]; let mut t = Tree(data.iter().collect()); println!("{:?} {:?} {:?}", t.next(), t.next_back(), Rev::from_tree(t));
    let words = "one two three four five six"; let m: BTreeMap<usize, BTreeSet<&str>> = words.split(' ').fold(BTreeMap::new(), |mut m, w| { m.entry(w.len()).or_insert_with(BTreeSet::new).insert(w); m }); println!("{m:?} {:?}", m.range(4..).flat_map(|(_, s)| s).copied().rev().collect::<Vec<_>>());
    let (a, (b, c)): (Vec<_>, (Vec<_>, Vec<_>)) = (0..4).map(|i| (i, (i * i, i.to_string()))).unzip(); println!("{a:?} {b:?} {c:?}");
    println!("{:?} {:?} {:?}", (1..=3).try_fold(0i8, |a, x| a.checked_add(x * 40)), (1..=3).rev().map(Some).sum::<Option<i32>>(), ["1", "2", "x"].iter().map(|s| s.parse::<i32>().ok()).product::<Option<i32>>());
    println!("{} {} {:?} {:?}", [1, 2, 3].iter().lt([1, 3].iter()), (0..5).is_sorted_by_key(|x| -x), [1.5, 0.5].iter().copied().reduce(f64::min), "hello".chars().rev().enumerate().find(|(_, c)| *c == 'l'));
    let l: LinkedList<_> = (1..4).chain(7..9).collect(); let mut d: VecDeque<_> = l.iter().map(|x| x * 2).collect(); d.rotate_left(2); d.make_contiguous().sort_by(|a, b| b.cmp(a)); println!("{l:?} {d:?} {:?}", d.iter().map_while(|x| (*x > 4).then_some(x / 2)).collect::<Vec<_>>());
    let mut v: Vec<i32> = (1..=12).collect(); let gone: Vec<i32> = v.extract_if(.., |x| *x % 3 == 0).collect(); v.drain(1..3); v.splice(..1, [100, 101]); v.dedup_by_key(|x| *x / 50); println!("{gone:?} {v:?} {:?} {:?}", v.binary_search(&5), v.rchunks(3).map(|c| c.iter().sum::<i32>()).collect::<Vec<_>>());
    let shared: Vec<Rc<str>> = iter::repeat(Rc::from("x")).take(3).collect(); println!("{} {:?}", Rc::strong_count(&shared[0]), iter::zip(shared.iter(), 0..).last()); let mut it = (1..4).peekable(); while let Some(x) = it.next() { print!("{x}{}", if it.peek().is_some() { ", " } else { "\n" }) }
}
trait CycleN: Iterator + Clone + Sized { fn cycle_n(self, n: usize) -> Vec<Self::Item> { iter::repeat_with(|| self.clone()).take(n).flatten().collect() } }
impl Clone for Countdown { fn clone(&self) -> Self { Countdown(self.0) } } impl CycleN for Countdown {}
trait FromTree<'a> { fn from_tree(t: Tree<'a>) -> Vec<i32>; } impl<'a> FromTree<'a> for Rev<Tree<'a>> { fn from_tree(t: Tree<'a>) -> Vec<i32> { t.rev().collect() } }
