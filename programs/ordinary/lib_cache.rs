use std::any::type_name;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::hash_map::{Entry, RandomState};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Debug;
use std::hash::{BuildHasher, Hash, Hasher};
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

#[derive(Debug)]
struct Node<K, V> { key: K, val: V, prev: Option<usize>, next: Option<usize> }
/// Forgets what was not used for longest.
struct Lru<K, V, S> { map: HashMap<K, usize, S>, nodes: Vec<Node<K, V>>, first: Option<usize>, last: Option<usize>, cap: usize, hits: Cell<(u32, u32)> }
impl<K: Hash + Eq + Clone, V> Lru<K, V, RandomState> { fn new(cap: usize) -> Self { assert!(cap > 0, "a cache of nothing"); Self::with_hasher(cap, RandomState::new()) } }
impl<K: Hash + Eq + Clone, V, S: BuildHasher> Lru<K, V, S> {
    fn with_hasher(cap: usize, s: S) -> Self { Lru { map: HashMap::with_capacity_and_hasher(cap, s), nodes: Vec::with_capacity(cap), first: None, last: None, cap, hits: Cell::default() } }
    fn unlink(&mut self, i: usize) {
        let (p, n) = (self.nodes[i].prev.take(), self.nodes[i].next.take());
        match p { Some(p) => self.nodes[p].next = n, None => self.first = n }
        match n { Some(n) => self.nodes[n].prev = p, None => self.last = p }
    }
    fn front(&mut self, i: usize) {
        self.nodes[i].next = self.first;
        if let Some(f) = self.first.replace(i) { self.nodes[f].prev = Some(i) } else { self.last = Some(i) }
    }
    fn get<Q>(&mut self, k: &Q) -> Option<&V> where K: std::borrow::Borrow<Q>, Q: Hash + Eq + ?Sized {
        let (h, m) = self.hits.get();
        let Some(&i) = self.map.get(k) else { self.hits.set((h, m + 1)); return None };
        self.hits.set((h + 1, m));
        if self.first != Some(i) { self.unlink(i); self.front(i); }
        Some(&self.nodes[i].val)
    }
    fn put(&mut self, k: K, v: V) -> Option<(K, V)> {
        if let Entry::Occupied(e) = self.map.entry(k.clone()) { let i = *e.get(); let old = std::mem::replace(&mut self.nodes[i].val, v); self.unlink(i); self.front(i); return Some((k, old)); }
        if self.nodes.len() < self.cap { let i = self.nodes.len(); self.nodes.push(Node { key: k.clone(), val: v, prev: None, next: None }); self.map.insert(k, i); self.front(i); return None; }
        let i = self.last.expect("it is full");
        self.unlink(i);
        let old = std::mem::replace(&mut self.nodes[i], Node { key: k.clone(), val: v, prev: None, next: None });
        self.map.remove(&old.key);
        self.map.insert(k, i);
        self.front(i);
        Some((old.key, old.val))
    }
    fn iter(&self) -> impl Iterator<Item = (&K, &V)> { std::iter::successors(self.first, |&i| self.nodes[i].next).map(|i| { let n = &self.nodes[i]; (&n.key, &n.val) }) }
}
struct Memo<A, R> { f: Box<dyn Fn(&Memo<A, R>, A) -> R>, known: RefCell<HashMap<A, R>>, calls: Cell<usize> }
impl<A: Hash + Eq + Clone, R: Clone> Memo<A, R> {
    fn new(f: impl Fn(&Memo<A, R>, A) -> R + 'static) -> Self { Memo { f: Box::new(f), known: RefCell::default(), calls: Cell::new(0) } }
    fn call(&self, a: A) -> R {
        if let Some(r) = self.known.borrow().get(&a) { return r.clone() }
        self.calls.set(self.calls.get() + 1);
        let r = (self.f)(self, a.clone());
        self.known.borrow_mut().entry(a).or_insert(r).clone()
    }
}
#[derive(Debug, Default)]
struct Interner { ids: HashMap<Rc<str>, u32>, names: Vec<Rc<str>> }
impl Interner { fn id(&mut self, s: &str) -> u32 { if let Some(&i) = self.ids.get(s) { return i } let r: Rc<str> = s.into(); let i = self.names.len() as u32; self.names.push(Rc::clone(&r)); self.ids.insert(r, i); i } }
struct Pool<T> { free: Rc<RefCell<Vec<T>>>, made: Cell<u32> }
struct Loan<T> { it: Option<T>, home: Rc<RefCell<Vec<T>>> }
impl<T: Default> Pool<T> { fn get(&self) -> Loan<T> { let it = self.free.borrow_mut().pop().unwrap_or_else(|| { self.made.set(self.made.get() + 1); T::default() }); Loan { it: Some(it), home: self.free.clone() } } }
impl<T> Deref for Loan<T> { type Target = T; fn deref(&self) -> &T { self.it.as_ref().unwrap() } }
impl<T> DerefMut for Loan<T> { fn deref_mut(&mut self) -> &mut T { self.it.as_mut().unwrap() } }
impl<T> Drop for Loan<T> { fn drop(&mut self) { self.home.borrow_mut().extend(self.it.take()) } }
struct Typed<T> { id: usize, _of: PhantomData<fn() -> T> }
impl<T> Clone for Typed<T> { fn clone(&self) -> Self { *self } }
impl<T> Copy for Typed<T> {}
#[derive(Clone, Default)]
struct Fnv(u64);
impl Hasher for Fnv { fn finish(&self) -> u64 { self.0 } fn write(&mut self, b: &[u8]) { for x in b { self.0 = (self.0 ^ *x as u64).wrapping_mul(0x100_0000_01b3) } } }
fn show<K: Debug, V: Debug>(it: impl Iterator<Item = (K, V)>) -> String { it.map(|(k, v)| format!("{k:?}={v:?}")).collect::<Vec<_>>().join(" ") }

fn main() {
    let mut c = Lru::new(3);
    for (i, w) in "a b c a d a e".split(' ').enumerate() { let old = c.put(w.to_string(), i); println!("{w}: {:<24} out {old:?}", show(c.iter())); }
    println!("{:?}", c.get("d")); println!("{:?}", c.get("zz")); println!("{:?} {}", c.hits, show(c.iter()));
    let mut f = Lru::with_hasher(2, std::hash::BuildHasherDefault::<Fnv>::default()); f.put((1, 'x'), 1.5); f.put((2, 'y'), 2.5); f.get(&(1, 'x')); f.put((3, 'z'), 3.5); println!("{}", show(f.iter()));
    let fib = Memo::new(|m: &Memo<u32, u64>, n| if n < 2 { n as u64 } else { m.call(n - 1) + m.call(n - 2) });
    println!("{} after {} calls, again {} {}", fib.call(80), fib.calls.get(), fib.call(50), fib.calls.get());
    let mut names = Interner::default(); let ids: Vec<u32> = "to be or not to be".split(' ').map(|w| names.id(w)).collect(); println!("{ids:?} {:?} {}", names.names, Rc::strong_count(&names.names[0]));
    let pool = Pool::<Vec<u8>> { free: Default::default(), made: Cell::new(0) };
    { let mut a = pool.get(); a.push(1); let b = pool.get(); println!("{} {}", a.len(), b.is_empty()); } { let mut a = pool.get(); a.extend_from_slice(&[7; 3]); a.sort(); println!("{:?} {}", *a, pool.made.get()); } println!("{}", pool.free.borrow().len());
    let once: OnceCell<String> = OnceCell::new(); println!("{:?} {} {} {:?}", once.get(), once.get_or_init(|| "first".into()), once.get_or_init(|| "second".into()), once.set("third".into()));
    let t: Typed<Vec<Option<u8>>> = Typed { id: 4, _of: PhantomData }; fn of<T>(t: Typed<T>) -> String { format!("{} {}", t.id, type_name::<T>()) } println!("{} {}", of(t), of(t.clone()));
    println!("{} {} {}", size_of::<Option<Rc<str>>>(), size_of::<Typed<String>>(), size_of_val(&[0u16; 5]));
    let s = RandomState::new(); println!("{}", s.hash_one("a") == s.hash_one(String::from("a")));
    let uniq: HashSet<_> = [1, 2, 3].into(); let more: BTreeMap<_, _> = uniq.union(&HashSet::from([3, 4])).map(|x| (*x, x * x)).collect(); println!("{more:?}");
}
