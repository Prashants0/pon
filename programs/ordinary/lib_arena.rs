use std::collections::VecDeque;
use std::fmt::{self, Debug, Display};
use std::iter::FusedIterator;
use std::ops::{Bound, Index, IndexMut, RangeBounds};

/// An ordered map as a treap in one list.
#[derive(Clone)]
struct Treap<K, V> { nodes: Vec<Node<K, V>>, free: Vec<u32>, root: Link, seed: u32 }
type Link = Option<Id>;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Id(std::num::NonZeroU32);
impl Id { fn new(i: usize) -> Id { Id(std::num::NonZeroU32::new(i as u32 + 1).unwrap()) } fn at(self) -> usize { self.0.get() as usize - 1 } }
#[derive(Clone, Debug)]
struct Node<K, V> { pair: Option<(K, V)>, prio: u32, size: u32, kids: [Link; 2] }
impl<K, V> Index<Id> for Treap<K, V> { type Output = Node<K, V>; fn index(&self, i: Id) -> &Node<K, V> { &self.nodes[i.at()] } }
impl<K, V> IndexMut<Id> for Treap<K, V> { fn index_mut(&mut self, i: Id) -> &mut Node<K, V> { &mut self.nodes[i.at()] } }
impl<K, V> Default for Treap<K, V> { fn default() -> Self { Treap { nodes: vec![], free: vec![], root: None, seed: 2463534242 } } }
impl<K: Ord, V> Treap<K, V> {
    fn size(&self, l: Link) -> u32 { l.map_or(0, |i| self[i].size) }
    fn key(&self, i: Id) -> &K { &self[i].pair.as_ref().expect("it is in the tree").0 }
    fn fix(&mut self, i: Id) -> Link { let [a, b] = self[i].kids; self[i].size = 1 + self.size(a) + self.size(b); Some(i) }
    fn random(&mut self) -> u32 { for (l, n) in [(true, 13), (false, 17), (true, 5)] { self.seed ^= if l { self.seed << n } else { self.seed >> n } } self.seed }
    fn split(&mut self, t: Link, k: &K, with: bool) -> (Link, Link) {
        let Some(i) = t else { return (None, None) };
        let left = if with { self.key(i) <= k } else { self.key(i) < k };
        let (a, b) = { let kid = self[i].kids[left as usize]; self.split(kid, k, with) };
        if left { self[i].kids[1] = a; (self.fix(i), b) } else { self[i].kids[0] = b; (a, self.fix(i)) }
    }
    fn join(&mut self, a: Link, b: Link) -> Link {
        match (a, b) {
            (None, x) | (x, None) => x,
            (Some(x), Some(y)) if self[x].prio > self[y].prio => { let r = self[x].kids[1]; self[x].kids[1] = self.join(r, b); self.fix(x) }
            (_, Some(y)) => { let l = self[y].kids[0]; self[y].kids[0] = self.join(a, l); self.fix(y) }
        }
    }
    fn insert(&mut self, k: K, v: V) -> Option<V> {
        let root = self.root.take();
        let (a, rest) = self.split(root, &k, false);
        let (mid, b) = self.split(rest, &k, true);
        let (mid, old) = if let Some(m) = mid { (Some(m), self[m].pair.replace((k, v)).map(|p| p.1)) } else {
            let node = Node { pair: Some((k, v)), prio: self.random(), size: 1, kids: [None; 2] };
            let i = match self.free.pop() { Some(i) => { self.nodes[i as usize] = node; i as usize } None => { self.nodes.push(node); self.nodes.len() - 1 } };
            (Some(Id::new(i)), None)
        };
        let left = self.join(a, mid);
        self.root = self.join(left, b);
        old
    }
    fn remove(&mut self, k: &K) -> Option<(K, V)> {
        let root = self.root.take();
        let (a, rest) = self.split(root, k, false);
        let (mid, b) = self.split(rest, k, true);
        self.root = self.join(a, b);
        let m = mid?;
        self.free.push(m.at() as u32);
        self[m].pair.take()
    }
    fn get(&self, k: &K) -> Option<&V> { let mut at = self.root; while let Some(i) = at { let (key, v) = self[i].pair.as_ref()?; at = match k.cmp(key) { std::cmp::Ordering::Less => self[i].kids[0], std::cmp::Ordering::Greater => self[i].kids[1], std::cmp::Ordering::Equal => return Some(v) } } None }
    fn nth(&self, mut n: u32) -> Option<(&K, &V)> { let mut at = self.root; loop { let i = at?; let l = self.size(self[i].kids[0]); at = match n.checked_sub(l) { None => self[i].kids[0], Some(0) => return self[i].pair.as_ref().map(|(k, v)| (k, v)), Some(m) => { n = m - 1; self[i].kids[1] } } } }
    fn range<R: RangeBounds<K>>(&self, r: R) -> impl Iterator<Item = (&K, &V)> {
        let from = match r.start_bound() { Bound::Unbounded => 0, Bound::Included(k) => self.rank(k, false), Bound::Excluded(k) => self.rank(k, true) };
        let to = match r.end_bound() { Bound::Unbounded => self.size(self.root), Bound::Included(k) => self.rank(k, true), Bound::Excluded(k) => self.rank(k, false) };
        (from..to).filter_map(|i| self.nth(i))
    }
    fn rank(&self, k: &K, with: bool) -> u32 { let (mut at, mut n) = (self.root, 0); while let Some(i) = at { if self.key(i) < k || with && self.key(i) == k { n += 1 + self.size(self[i].kids[0]); at = self[i].kids[1] } else { at = self[i].kids[0] } } n }
    fn iter(&self) -> Iter<'_, K, V> { let mut it = Iter { of: self, stack: vec![], left: self.size(self.root) as usize }; it.down(self.root); it }
    fn height(&self) -> usize { let mut q: VecDeque<(usize, Id)> = self.root.map(|r| (1, r)).into_iter().collect(); let mut most = 0; while let Some((h, i)) = q.pop_front() { most = most.max(h); q.extend(self[i].kids.iter().flatten().map(|&k| (h + 1, k))) } most }
}
struct Iter<'t, K, V> { of: &'t Treap<K, V>, stack: Vec<Id>, left: usize }
impl<K: Ord, V> Iter<'_, K, V> { fn down(&mut self, mut at: Link) { while let Some(i) = at { self.stack.push(i); at = self.of[i].kids[0] } } }
impl<'t, K: Ord, V> Iterator for Iter<'t, K, V> { type Item = (&'t K, &'t V); fn next(&mut self) -> Option<Self::Item> { let i = self.stack.pop()?; self.down(self.of[i].kids[1]); self.left -= 1; let (k, v) = self.of[i].pair.as_ref()?; Some((k, v)) } fn size_hint(&self) -> (usize, Option<usize>) { (self.left, Some(self.left)) } }
impl<K: Ord, V> ExactSizeIterator for Iter<'_, K, V> {}
impl<K: Ord, V> FusedIterator for Iter<'_, K, V> {}
impl<'t, K: Ord, V> IntoIterator for &'t Treap<K, V> { type Item = (&'t K, &'t V); type IntoIter = Iter<'t, K, V>; fn into_iter(self) -> Iter<'t, K, V> { self.iter() } }
impl<K: Ord, V> FromIterator<(K, V)> for Treap<K, V> { fn from_iter<I: IntoIterator<Item = (K, V)>>(it: I) -> Self { let mut t = Treap::default(); for (k, v) in it { t.insert(k, v); } t } }
impl<K: Ord + Debug, V: Debug> Debug for Treap<K, V> { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.debug_map().entries(self).finish() } }
struct Shown<'t, K, V>(&'t Treap<K, V>);
impl<K: Ord + Display, V> Display for Shown<'_, K, V> { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { fn go<K: Ord + Display, V>(t: &Treap<K, V>, l: Link, f: &mut fmt::Formatter<'_>) -> fmt::Result { let Some(i) = l else { return f.write_str(".") }; let [a, b] = t[i].kids; if a.or(b).is_none() { return Display::fmt(t.key(i), f) } f.write_str("(")?; go(t, a, f)?; write!(f, " {} ", t.key(i))?; go(t, b, f)?; f.write_str(")") } go(self.0, self.0.root, f) } }

fn main() {
    let mut t: Treap<u32, String> = (0..12).map(|i| (i * 7 % 12, format!("v{i}"))).collect();
    println!("{t:?}\n{} height {}", Shown(&t), t.height());
    println!("{:?}", t.insert(5, "new".to_owned())); println!("{:?}", t.get(&5)); println!("{:?}", t.remove(&99));
    println!("{:?}", t.remove(&0)); println!("{:?} {:?}", t.nth(0), t.nth(11));
    println!("{:?}", t.range(3..6).map(|(k, _)| *k).collect::<Vec<_>>());
    println!("{:?} {}", t.range((Bound::Excluded(3), Bound::Included(6))).map(|p| p.0).collect::<Vec<_>>(), t.range(9..).count());
    let it = t.iter(); println!("{} {:?}", it.len(), it.size_hint());
    println!("{}", t.iter().zip(t.iter().skip(1)).all(|(a, b)| a.0 < b.0));
    let mut big = Treap::default(); let mut model = std::collections::BTreeMap::new(); let mut x = 1u64;
    for i in 0..3000u32 { x = x * 48271 % 0x7fff_ffff; let k = (x % 500) as u16; if x % 3 == 0 { assert_eq!(big.remove(&k), model.remove_entry(&k)) } else { assert_eq!(big.insert(k, i), model.insert(k, i)) } }
    println!("{} {} {} {}", big.iter().eq(model.iter()), big.iter().len(), big.height() < 30, big.nodes.len() == big.free.len() + model.len());
    let c = big.clone(); println!("{:?}", c.into_iter().map(|(_, v)| *v as u64).sum::<u64>() == model.values().map(|&v| u64::from(v)).sum());
    println!("{:?}", ["b", "a", "c"].into_iter().map(|s| (s, s.len())).collect::<Treap<_, _>>());
}
