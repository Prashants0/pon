// When what is in a Cell or RefCell goes away: on set, replace, take, swap, into_inner and through Ref::map, and in
// structs, lists, maps, closures and trees with an `impl Drop` of their own.
use std::cell::{Cell, Ref, RefCell, RefMut};
use std::collections::{BTreeMap, HashMap};
use std::rc::{Rc, Weak};

#[derive(Debug, PartialEq)]
struct D(String, i32);
impl D { fn new(n: i32) -> D { println!("  new {n}"); D(format!("d{n}"), n) } }
impl Drop for D { fn drop(&mut self) { println!("  drop {} {}", self.0, self.1); } }
impl Default for D { fn default() -> D { D::new(0) } }

struct Two { a: Cell<Option<D>>, b: RefCell<D>, c: D }
struct Tree { name: D, kids: RefCell<Vec<Rc<Tree>>>, up: RefCell<Weak<Tree>> }
impl Drop for Two { fn drop(&mut self) { println!("  drop Two {}", self.b.borrow().1); } }

fn order() {
    let _x = Two { a: Cell::new(Some(D::new(1))), b: RefCell::new(D::new(2)), c: D::new(3) };
    let _y = RefCell::new(D::new(4));
    let _z = Cell::new(D::new(5));
    println!("end {}", _x.c.1);
}
fn cells() {
    let c = Cell::new(D::new(10));
    c.set(D::new(11));
    println!("after set");
    let old = c.replace(D::new(12));
    println!("old {}", old.1);
    let t = c.take();
    println!("took {}", t.1);
    let other = Cell::new(D::new(13));
    c.swap(&other);
    c.swap(&c);
    println!("swapped");
    let mut m = Cell::new(D::new(14));
    m.get_mut().1 = 15;
    let i = m.into_inner();
    println!("inner {}", i.1);
    let o = Cell::new(Some(D::new(16)));
    if let Some(d) = o.take() { println!("got {}", d.1); }
    println!("empty {}", o.take().is_none());
}
fn refcells() {
    let c = RefCell::new((D::new(20), vec![D::new(21), D::new(22)]));
    {
        let first = Ref::map(c.borrow(), |x| &x.0);
        println!("{} {}", first.1, c.try_borrow_mut().is_err());
        let v = Ref::map(c.borrow(), |x| &x.1[1]);
        drop(first);
        println!("{} {}", v.1, c.try_borrow_mut().is_err());
    }
    println!("free {}", c.try_borrow_mut().is_ok());
    {
        let mut v = RefMut::map(c.borrow_mut(), |x| &mut x.1);
        v.push(D::new(23));
        let gone = v.remove(0);
        println!("gone {} {}", gone.1, c.try_borrow().is_err());
        let mut last = RefMut::map(v, |v| v.last_mut().unwrap());
        *last = D::new(24);
        println!("set {}", last.1);
    }
    println!("free {}", c.try_borrow().is_ok());
    let old = c.replace((D::new(25), vec![]));
    println!("old {}", old.1.len());
    drop(old);
    c.borrow_mut().0 = D::new(26);
    let taken = std::mem::take(&mut c.borrow_mut().1);
    println!("taken {}", taken.len());
    let d = std::mem::replace(&mut c.borrow_mut().0, D::new(27));
    println!("d {}", d.1);
    let (a, b) = c.into_inner();
    println!("inner {} {}", a.1, b.len());
}
fn swaps() {
    let (a, b) = (RefCell::new(D::new(30)), RefCell::new(D::new(31)));
    a.swap(&b);
    println!("{} {}", a.borrow().1, b.borrow().1);
    let t = a.take();
    println!("{} {}", t.1, a.borrow().1);
    std::mem::swap(&mut *a.borrow_mut(), &mut *b.borrow_mut());
    println!("{:?} {:?}", a, b);
    let busy = b.borrow_mut();
    println!("{b:?} {:?} {}", b.try_borrow().err(), b.try_borrow_mut().err().map_or(String::new(), |e| e.to_string()));
    drop(busy);
}
fn trees() {
    let root = Rc::new(Tree { name: D::new(40), kids: RefCell::new(vec![]), up: RefCell::new(Weak::new()) });
    for n in 41..44 {
        let kid = Rc::new(Tree { name: D::new(n), kids: RefCell::default(), up: RefCell::new(Rc::downgrade(&root)) });
        root.kids.borrow_mut().push(kid);
    }
    let k = root.kids.borrow()[1].clone();
    println!("up {}", k.up.borrow().upgrade().map_or(-1, |u| u.name.1));
    drop(root);
    println!("root gone {}", k.up.borrow().upgrade().is_none());
    println!("kids {}", k.kids.borrow().len());
}
fn maps() {
    let mut m: BTreeMap<i32, RefCell<Vec<D>>> = BTreeMap::new();
    for i in 0..3 { m.entry(i % 2).or_default().borrow_mut().push(D::new(50 + i)); }
    m.insert(0, RefCell::new(vec![D::new(60)]));
    println!("{:?}", m.values().map(|v| v.borrow().len()).collect::<Vec<_>>());
    let gone = m.remove(&1).map(RefCell::into_inner);
    println!("{}", gone.as_ref().map_or(0, Vec::len));
    let mut h: HashMap<i32, Cell<Option<D>>> = HashMap::new();
    h.insert(1, Cell::new(Some(D::new(61))));
    h[&1].set(None);
    h[&1].set(Some(D::new(62)));
    println!("maps end");
}
fn moved(early: bool) -> RefCell<D> {
    let a = RefCell::new(D::new(70));
    let b = Cell::new(D::new(71));
    if early { return a; }
    let s = (a, b);
    let arr = [RefCell::new(D::new(72)), RefCell::new(D::new(73))];
    arr[0].borrow_mut().1 += 100;
    let f = move || s.1.replace(D::new(74)).1;
    println!("f {}", f());
    let [x, _] = arr;
    x
}
fn main() {
    println!("order"); order();
    println!("cells"); cells();
    println!("refcells"); refcells();
    println!("swaps"); swaps();
    println!("trees"); trees();
    println!("maps"); maps();
    println!("moved"); let a = moved(true); let b = moved(false); println!("{} {}", a.borrow().1, b.borrow().1); drop(a);
    println!("end");
}
