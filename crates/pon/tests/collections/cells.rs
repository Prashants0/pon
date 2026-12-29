//! What changes behind `&`: cells in structs, enums, lists and closures, reached in two ways at once and across calls.
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::{Rc, Weak};

#[derive(Debug, Default)]
struct Stats { hits: Cell<u32>, name: String, last: Cell<Option<u8>>, log: RefCell<Vec<String>> }
impl Stats {
    fn hit(&self, by: u32) -> u32 { let before = self.hits.get(); self.hits.set(before + by); self.note(by); self.hits.get() - before }
    fn note(&self, by: u32) { self.last.set(if by > 200 { None } else { Some(by as u8) }); self.log.borrow_mut().push(format!("{}+{by}", self.name)); }
}
fn twice(s: &Stats) -> (u32, u32) { let a = s.hits.get(); s.hit(3); let b = s.hits.get(); (a, b) }
fn alias(a: &Cell<i64>, b: &Cell<i64>) -> i64 { let x = a.get(); b.set(x + 1); let y = a.get(); a.set(y * 2); x * 1000 + y * 100 + b.get() }
fn pair(p: &(u8, Cell<u8>), c: &Cell<u8>) -> u8 { let x = p.1.get(); c.set(9); x + p.1.get() + p.0 }
struct Holder<'a> { c: &'a Cell<i32>, own: Cell<i32> }
impl Holder<'_> { fn go(&self) { for i in 0..10 { self.c.set(self.c.get() + i); self.own.set(self.own.get() + self.c.get()) } } }
enum Kind { Count(Cell<u64>), Text(RefCell<String>), Nothing }
impl Kind { fn poke(&self) -> usize { match self { Kind::Count(c) => { c.set(c.get() * 3 + 1); c.get() as usize } Kind::Text(t) => { t.borrow_mut().push('x'); t.borrow().len() } Kind::Nothing => 0 } } }
trait Poke { fn poke(&self) -> i32; fn seen(&self) -> i32; }
struct A { n: Cell<i32> }
struct B(RefCell<Vec<i32>>);
impl Poke for A { fn poke(&self) -> i32 { let b = self.n.get(); self.n.set(b + 1); b } fn seen(&self) -> i32 { self.n.get() } }
impl Poke for B { fn poke(&self) -> i32 { let n = self.0.borrow().len() as i32; self.0.borrow_mut().push(n * n); n } fn seen(&self) -> i32 { self.0.borrow().iter().sum() } }
fn around(p: &dyn Poke, n: i32) -> i32 { let before = p.seen(); for _ in 0..n { p.poke(); } p.seen() - before }
fn wrap<T: Poke>(t: &T) -> i32 { let a = t.seen(); t.poke(); t.poke(); a * 100 + t.seen() }
#[derive(Debug)]
struct Tree { value: i32, up: RefCell<Weak<Tree>>, down: RefCell<Vec<Rc<Tree>>> }
fn sum(t: &Rc<Tree>) -> i32 { t.value + t.down.borrow().iter().map(sum).sum::<i32>() }
struct Memo { seen: RefCell<HashMap<u64, u64>>, calls: Cell<usize> }
impl Memo { fn fib(&self, n: u64) -> u64 { self.calls.set(self.calls.get() + 1); if n < 2 { return n } if let Some(&x) = self.seen.borrow().get(&n) { return x } let x = self.fib(n - 1) + self.fib(n - 2); self.seen.borrow_mut().insert(n, x); x } }
#[derive(Clone, PartialEq, Debug)]
struct Both { a: Cell<i32>, b: RefCell<Vec<u8>>, c: [Cell<u16>; 3], d: Option<Cell<bool>> }
fn change(b: &Both, i: usize) -> u16 { let x = b.c[i].get(); b.c[(i + 1) % 3].set(x + 7); b.c[i].set(1); if let Some(d) = &b.d { d.set(!d.get()) } b.c[(i + 1) % 3].get() + b.c[i].get() }
fn total(all: &[Cell<i32>]) -> i32 { let mut s = 0; for (i, c) in all.iter().enumerate() { if i + 1 < all.len() { all[i + 1].set(all[i + 1].get() + c.get()) } s += c.get() } s }
fn first() {
    let s = Stats { name: "s".into(), ..Default::default() };
    println!("{} {:?} {} {:?} {:?}", s.hit(4), twice(&s), s.hit(250), s.last.get(), s);
    let c = Cell::new(5); println!("{} {}", alias(&c, &c), c.get());
    let d = Cell::new(8); println!("{} {} {}", alias(&c, &d), c.get(), d.get());
    let p = (1, Cell::new(2)); println!("{}", pair(&p, &p.1));
    let x = Cell::new(1); let h = Holder { c: &x, own: Cell::new(0) }; h.go(); h.go(); println!("{} {}", x.get(), h.own.get());
    for k in [Kind::Count(Cell::new(2)), Kind::Text(RefCell::new("ab".into())), Kind::Nothing] { println!("{} {} {}", k.poke(), k.poke(), k.poke()) }
    let (a, b) = (A { n: Cell::new(3) }, B(RefCell::new(vec![5])));
    let all: Vec<&dyn Poke> = vec![&a, &b, &a]; for p in &all { println!("{}", around(*p, 4)) } println!("{} {}", wrap(&a), wrap(&b));
    let root = Rc::new(Tree { value: 1, up: RefCell::new(Weak::new()), down: RefCell::default() });
    for i in 2..5 { let t = Rc::new(Tree { value: i, up: RefCell::new(Rc::downgrade(&root)), down: RefCell::new(vec![]) }); root.down.borrow_mut().push(t); }
    let kid = Rc::clone(&root.down.borrow()[1]); println!("{} {} {} {}", sum(&root), kid.up.borrow().upgrade().unwrap().value, Rc::strong_count(&kid), Rc::weak_count(&root));
    let m = Memo { seen: RefCell::new(HashMap::new()), calls: Cell::new(0) }; println!("{} {}", m.fib(60), m.calls.get());
    let b1 = Both { a: Cell::new(1), b: RefCell::new(vec![1, 2]), c: [Cell::new(1), Cell::new(2), Cell::new(3)], d: Some(Cell::new(false)) };
    let b2 = b1.clone(); println!("{}", b1 == b2); println!("{} {}", change(&b1, 0), change(&b1, 2)); println!("{} {:?} {:?}", b1 == b2, b1, b2);
    let v: Vec<Cell<i32>> = (1..6).map(Cell::new).collect(); println!("{} {}", total(&v), v.iter().map(|c| c.get()).sum::<i32>());
    let n = Cell::new(0); let add = |k: i32| { n.set(n.get() + k); n.get() }; println!("{} {} {}", add(2), add(3), n.get());
    let own = Cell::new(10); let next = move || { own.set(own.get() + 1); own.get() }; println!("{} {}", next(), next());
    let f: Box<dyn Fn() -> i32> = { let k = Cell::new(100); Box::new(move || { k.set(k.get() - 1); k.get() }) }; println!("{} {} {}", f(), f(), f());
    let mut r = RefCell::new(String::from("q")); r.get_mut().push('!'); { let mut g = r.borrow_mut(); g.push('?'); } println!("{} {:?}", r.borrow(), r); let old = r.replace("new".into()); println!("{old} {}", r.borrow().len()); println!("{}", r.take());
    let g = r.borrow_mut(); println!("{:?}", r); drop(g); println!("{:?}", r);
    let mut c2 = Cell::new(3u8); *c2.get_mut() += 1; println!("{:?} {} {} {}", c2, c2.replace(9), c2.take(), c2.get()); println!("{}", c2.into_inner());
    let shared = Rc::new(RefCell::new(vec![1])); let other = shared.clone(); shared.borrow_mut().push(2); { let g = other.borrow(); println!("{:?} {}", g, g.len()); } println!("{:?}", Rc::try_unwrap(other).is_err());
    let nested = RefCell::new(RefCell::new(Cell::new(1))); nested.borrow().borrow_mut().set(5); println!("{:?}", nested);
}
fn times<F: Fn() -> i32>(f: F, n: i32) -> i32 { let mut s = 0; for _ in 0..n { s += f() } s }
fn times_ref(f: &dyn Fn() -> i32, n: i32) -> i32 { let mut s = 0; for _ in 0..n { s += f() } s }
fn times_impl(f: impl Fn(i32) -> i32, n: i32) -> i32 { f(n) + f(n + 1) + f(n + 2) }
fn make(start: i32) -> impl Fn() -> i32 { let c = Cell::new(start); move || { c.set(c.get() * 2); c.get() } }
fn boxed(v: Vec<i32>) -> Box<dyn Fn(i32) -> usize> { let r = RefCell::new(v); Box::new(move |x| { r.borrow_mut().push(x); r.borrow().len() }) }
fn once<F: FnOnce() -> i32>(f: F) -> i32 { f() }
struct Counter { next: Cell<u32>, names: RefCell<BTreeMap<String, u32>> }
impl Counter { fn id(&self, name: &str) -> u32 { if let Some(&i) = self.names.borrow().get(name) { return i } let i = self.next.get(); self.next.set(i + 1); self.names.borrow_mut().insert(name.to_string(), i); i } }
struct Shared { all: Vec<Rc<Counter>>, now: Cell<usize> }
impl Shared { fn turn(&self) -> &Counter { let i = self.now.get(); self.now.set((i + 1) % self.all.len()); &self.all[i] } }
#[derive(Clone, Debug)]
struct Grid { cells: Vec<Vec<Cell<u8>>>, size: (usize, usize) }
impl Grid {
    fn around(&self, y: usize, x: usize) -> usize { let mut n = 0; for dy in [self.size.0 - 1, 0, 1] { for dx in [self.size.1 - 1, 0, 1] { if (dy, dx) != (0, 0) && self.cells[(y + dy) % self.size.0][(x + dx) % self.size.1].get() & 1 == 1 { n += 1 } } } n }
    fn step(&self) { for y in 0..self.size.0 { for x in 0..self.size.1 { let c = &self.cells[y][x]; let n = self.around(y, x); if n == 3 || n == 2 && c.get() & 1 == 1 { c.set(c.get() | 2) } } } for row in &self.cells { for c in row { c.set(c.get() >> 1) } } }
}
fn swap(a: &Cell<(u8, u32)>, b: &Cell<(u8, u32)>) { let x = a.get(); a.set(b.get()); b.set(x) }
fn fill(slots: &[Cell<Option<u16>>; 4], i: usize) -> Option<u16> { let old = slots[i].replace(Some(i as u16)); if i > 0 { let x = fill(slots, i - 1); slots[i].set(x.map(|x| x + 10)); } old.or(slots[i].get()) }
#[inline(never)] fn reads(c: &Cell<u64>, f: &dyn Fn()) -> u64 { let a = c.get(); f(); let b = c.get(); f(); a * 10000 + b * 100 + c.get() }
fn keep(c: Cell<i32>, n: i32) -> Cell<i32> { if n == 0 { return c } c.set(c.get() + n); keep(c, n - 1) }
fn second() {
    println!("{} {}", times(make(1), 5), { let f = make(3); f() + f() + times(&f, 2) });
    let c = Cell::new(1); println!("{}", times_ref(&move || { c.set(c.get() + 1); c.get() }, 4));
    let c = Cell::new(1); println!("{} {}", times_ref(&|| { c.set(c.get() + 1); c.get() }, 4), c.get());
    let b = boxed(vec![1]); println!("{} {} {}", b(1), b(2), b(3));
    let r = RefCell::new(vec![0]); println!("{} {:?}", times_impl(|x| { r.borrow_mut().push(x); r.borrow().iter().sum() }, 3), r);
    let c = Cell::new(9); println!("{}", once(move || c.replace(3) + c.get()));
    let s = Shared { all: (0..3).map(|i| Rc::new(Counter { next: Cell::new(i * 10), names: RefCell::default() })).collect(), now: Cell::new(1) };
    for w in "a b a c b a d a b c e".split(' ') { print!("{} ", s.turn().id(w)) } println!("{}", s.now.get());
    let g = Grid { cells: (0..8).map(|y| (0..8).map(|x| Cell::new(((y * 3 + x * 5) % 4 == 1) as u8)).collect()).collect(), size: (8, 8) };
    let old = g.clone(); for _ in 0..5 { g.step() } let n = |g: &Grid| g.cells.iter().flatten().map(|c| c.get() as u32).sum::<u32>(); println!("{} {}", n(&old), n(&g));
    let (a, b) = (Cell::new((1, 2)), Cell::new((3, 4))); swap(&a, &b); swap(&a, &a); println!("{:?} {:?}", a, b);
    let slots = [Cell::new(None), Cell::new(Some(5)), Cell::new(None), Cell::new(Some(7))]; println!("{:?} {:?}", fill(&slots, 3), slots);
    let c = Cell::new(1); println!("{}", reads(&c, &|| c.set(c.get() * 3)));
    println!("{}", keep(Cell::new(0), 100).get());
    let v = vec![Cell::new(1); 3]; v[1].set(5); println!("{:?}", v); let mut w = v; w.push(Cell::new(2)); w.sort_by_key(|c| c.get()); println!("{:?}", w);
    let t = (Cell::new(1), RefCell::new("x".to_string())); { let (a, b) = &t; a.set(2); b.borrow_mut().push('y'); } let (a, b) = t; println!("{} {}", a.get(), b.into_inner());
    let o = Some(Cell::new(4)); if let Some(c) = &o { c.set(8) } println!("{:?}", o.map(|c| c.get() + 1));
    let x: Rc<RefCell<Vec<Rc<Cell<i32>>>>> = Rc::default(); for i in 0..4 { x.borrow_mut().push(Rc::new(Cell::new(i))) } let last = x.borrow()[3].clone(); last.set(50); println!("{:?} {}", x, Rc::strong_count(&last));
    let r = RefCell::new(3); { let mut g = r.borrow_mut(); *g += 1; let h = &mut *g; *h *= 2; } println!("{}", r.borrow());
}
fn main() { first(); second() }
