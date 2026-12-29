// What `==`, `<`, `{}` and other functions of the program change behind a `&` in a variable or value that nobody borrows.
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::fmt;
use std::hash::{Hash, Hasher};
#[derive(Default)]
struct L(u8, RefCell<Vec<u64>>);
impl L { fn new(n: u8) -> L { L(n, RefCell::new(vec![n as u64])) } fn seen(&self, n: u64) { self.1.borrow_mut().push(n) } }
impl Drop for L { fn drop(&mut self) { println!("drop {} {:?}", self.0, self.1.borrow()) } }
impl PartialEq for L { fn eq(&self, o: &L) -> bool { self.seen(1); o.seen(2); self.0 == o.0 } }
impl Eq for L {}
impl PartialOrd for L { fn partial_cmp(&self, o: &L) -> Option<Ordering> { self.seen(3); o.seen(4); self.0.partial_cmp(&o.0) } }
impl Ord for L { fn cmp(&self, o: &L) -> Ordering { self.seen(5); o.seen(6); self.0.cmp(&o.0) } }
impl fmt::Display for L { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { self.seen(7); write!(f, "L{}", self.0) } }
impl fmt::Debug for L { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { self.seen(8); write!(f, "l{}", self.0) } }
impl Clone for L { fn clone(&self) -> L { self.seen(9); L::new(self.0 + 100) } }
impl Hash for L { fn hash<H: Hasher>(&self, h: &mut H) { self.seen(10); self.0.hash(h) } }
impl std::ops::Add for L { type Output = L; fn add(self, o: L) -> L { self.seen(11); o.seen(12); L::new(self.0 + o.0) } }
impl std::ops::AddAssign<u8> for L { fn add_assign(&mut self, n: u8) { self.seen(13); self.0 += n } }
#[derive(PartialEq, PartialOrd, Debug, Clone)]
struct Two { a: L, b: (u32, Option<L>) }
fn same<T: PartialEq>(a: T, b: T) -> bool { a == b && !(a != b) }
fn most<T: PartialOrd>(a: T, b: T) -> T { if a > b { a } else { b } }
fn show<T: fmt::Display + fmt::Debug>(x: T) -> T { println!("{x} {x:?} {:>5}", x.to_string()); x }
fn give(n: u8) -> L { L::new(n) }
fn count(c: Cell<u32>, d: Cell<u32>) -> (bool, u32) { c.set(5); (c == d, c.get()) }
fn pick(x: Option<L>) -> u8 { match x { Some(x) if x == give(3) => { let y = x; println!("{y}"); y.0 } Some(x) => { if x < give(9) { 1 } else { 2 } } None => 0 } }
enum E { A(L), B(L), C([L; 2]), N }
fn either(e: E) -> u8 { match e { E::A(x) | E::B(x) if x == give(41) => { show(x).0 } E::C([x, y]) if x < y && y != give(43) => { drop(x); y.0 } E::C([x, _]) => x.0, E::A(x) | E::B(x) => x.0 + 1, E::N => 0 } }
fn chain(o: Option<L>) -> u8 { if let Some(x) = o && x == give(51) && x < give(60) { x.0 } else { 0 } }
fn main() {
    println!("{}", same(L::new(1), L::new(1)));
    println!("{}", most(L::new(1), L::new(2)).0);
    show(L::new(3));
    println!("{} {}", give(1) == give(2), give(1) + give(2) > give(3));
    println!("{:?}", count(Cell::new(1), Cell::new(5)));
    println!("{} {} {}", pick(Some(give(3))), pick(Some(give(4))), pick(None));
    let t = Two { a: give(1), b: (2, Some(give(3))) };
    let u = Two { a: give(1), b: (2, None) };
    println!("{} {:?} {t:?}", t == u, t.partial_cmp(&u));
    let w = t.clone(); drop(t); println!("{}", w <= u);
    let mut a = give(20); a += 1; let c = a.clone(); let l = vec![a, c]; println!("{:?}", l);
    let keep = move |x: L| { let r = x == l[0]; if r { l.len() } else { 7 } };
    println!("{} {}", keep(give(21)), keep(give(22)));
    let (p, q) = (give(30), give(31)); let r = if p < q { p } else { q }; println!("{r}");
    for e in [E::A(give(41)), E::B(give(41)), E::B(give(42)), E::C([give(41), give(43)]), E::C([give(41), give(44)]), E::C([give(44), give(43)]), E::N] { println!("= {}", either(e)) }
    println!("{} {} {}", chain(Some(give(51))), chain(Some(give(52))), chain(None));
    let n = give(61); match n { x if x == give(62) => println!("no"), x if x == give(61) => println!("{x}"), _ => {} }
    let n = give(63); match n { x if x == give(62) => println!("no"), _ => println!("{n}") }
    let mut heap = BinaryHeap::new(); for n in [3, 9, 4, 7] { heap.push(give(n)) }
    while let Some(x) = heap.pop() { println!("{}", x.0) }
    let mut v: Vec<(usize, Cell<u32>)> = (0..100).map(|i| (i * 7919 % 100, Cell::new(0))).collect();
    let mut calls = 0;
    v.sort_unstable_by(|a, b| { calls += 1; a.1.set(a.1.get() + 1); b.1.set(b.1.get() + 1); a.0.cmp(&b.0) });
    println!("{} {}", v.iter().map(|x| x.1.get()).sum::<u32>() == 2 * calls, v.iter().enumerate().all(|(i, x)| i == x.0));
}
