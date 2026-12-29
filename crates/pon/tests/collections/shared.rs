// `Rc` and `Weak` with contents of any size.
mod p0 { use std::rc::Rc; pub fn main() { let s: Rc<str> = Rc::from("héllo"); let t = s.clone(); println!("{s} {t:?} {} {} {}", s.len(), Rc::strong_count(&s), Rc::ptr_eq(&s, &t)); println!("{}", s.chars().rev().collect::<String>()); let u: Rc<str> = "héllo".into(); println!("{} {}", u == s, Rc::ptr_eq(&u, &s)); } }
mod p1 { use std::rc::Rc; pub fn main() { let s: Rc<str> = String::from("abc").into(); fn f(s: &str) -> usize { s.len() } println!("{} {}", f(&s), &s[1..]); match &*s { "abc" => println!("y"), _ => println!("n") } let r: &str = s.as_ref(); println!("{r} {}", &*s == "abc"); let e: Rc<str> = "".into(); println!("{} {e:?} {:?}", e.is_empty(), Rc::<str>::default()); } }
mod p2 { use std::rc::Rc; use std::collections::HashMap; pub fn main() { let mut m: HashMap<Rc<str>, i32> = HashMap::new(); let k: Rc<str> = Rc::from("k"); m.insert(k.clone(), 1); *m.entry(k.clone()).or_insert(0) += 5; println!("{:?} {:?} {} {}", m.get("k"), m.get(&k), m.contains_key("z"), Rc::strong_count(&k)); drop(m); println!("{}", Rc::strong_count(&k)); } }
mod p3 { use std::rc::Rc; use std::collections::{BTreeMap, HashSet, BTreeSet}; pub fn main() { let mut m: BTreeMap<Rc<str>, Vec<Rc<str>>> = BTreeMap::new(); m.entry("a".into()).or_default().push("x".into()); m.entry("a".into()).or_default().push("y".into()); println!("{m:?} {:?}", m.get("a").map(|v| v.len())); let s: HashSet<Rc<str>> = ["a", "b", "a"].iter().map(|x| Rc::from(*x)).collect(); println!("{} {}", s.len(), s.contains("b")); let b: BTreeSet<Rc<str>> = s.into_iter().collect(); println!("{b:?}"); } }
mod p4 { use std::rc::Rc; pub fn main() { let a: Rc<[i32]> = Rc::from(vec![1, 2, 3]); let b = Rc::clone(&a); println!("{a:?} {} {} {}", b.len(), b[1], b.iter().sum::<i32>()); for x in a.iter() { print!("{x} ") } println!("{:?} {}", &a[1..], a == b); let c: Rc<[i32]> = Rc::new([4, 5]); println!("{c:?}"); let d: Rc<[i32]> = (0..4).collect(); println!("{d:?} {:?}", Rc::<[u8]>::default()); let e: Rc<[u8]> = Rc::from([1, 2]); println!("{}", e.len()); let f: Rc<[String]> = Rc::from(&["a".to_string()][..]); println!("{f:?}"); } }
mod p5 { use std::rc::Rc; trait T { fn n(&self) -> i32; } struct A(i32); struct B; impl T for A { fn n(&self) -> i32 { self.0 } } impl T for B { fn n(&self) -> i32 { 2 } } impl Drop for A { fn drop(&mut self) { println!("drop {}", self.0) } } pub fn main() { let a: Rc<dyn T> = Rc::new(A(1)); let v: Vec<Rc<dyn T>> = vec![a.clone(), Rc::new(B), Rc::new(A(7))]; println!("{} {}", v.iter().map(|x| x.n()).sum::<i32>(), Rc::strong_count(&a)); drop(v); println!("{} {}", a.n(), Rc::strong_count(&a)); } }
mod p6 { use std::rc::Rc; pub fn main() { let k = 3; let f: Rc<dyn Fn(i32) -> i32> = Rc::new(move |x| x + k); let g = f.clone(); println!("{} {}", f(1), g(2)); let l: Vec<Rc<dyn Fn(i32) -> i32>> = vec![f, g, Rc::new(|x| x * 2)]; println!("{}", l.iter().fold(1, |a, f| f(a))); println!("{}", (l[2])(5)); } }
mod p7 { use std::rc::{Rc, Weak}; trait T { fn n(&self) -> i32; } struct A(i32); impl T for A { fn n(&self) -> i32 { self.0 } } pub fn main() { let a: Rc<dyn T> = Rc::new(A(4)); let w: Weak<dyn T> = Rc::downgrade(&a); println!("{:?}", w.upgrade().map(|x| x.n())); println!("{} {}", Rc::weak_count(&a), Weak::strong_count(&w)); drop(a); println!("{}", w.upgrade().is_none()); let e: Weak<dyn T> = Weak::<A>::new(); println!("{}", e.upgrade().is_none()); let x = Rc::new(A(2)); let y: Weak<dyn T> = Rc::downgrade(&x) as Weak<dyn T>; println!("{}", y.upgrade().unwrap().n()); } }
mod p8 { use std::rc::Rc; use std::cell::RefCell; #[derive(Debug)] struct N { v: i32, c: RefCell<Vec<Rc<N>>> } pub fn main() { let a = Rc::new(N { v: 1, c: RefCell::new(vec![]) }); let b = Rc::new(N { v: 2, c: RefCell::new(vec![a.clone()]) }); println!("{b:?} {}", Rc::strong_count(&a)); drop(b); println!("{}", Rc::strong_count(&a)); println!("{}", a.v); } }
mod p9 { use std::rc::Rc; pub fn main() { let mut a = Rc::new(5); *Rc::make_mut(&mut a) += 1; let b = a.clone(); *Rc::make_mut(&mut a) += 1; println!("{a} {b}"); let w = Rc::downgrade(&b); let mut b = b; *Rc::make_mut(&mut b) += 10; println!("{b} {:?}", w.upgrade()); println!("{:?} {:?}", Rc::get_mut(&mut b), Rc::try_unwrap(a)); let c = b.clone(); println!("{:?} {}", Rc::try_unwrap(b), Rc::unwrap_or_clone(c)); } }
mod p10 { use std::rc::{Rc, Weak}; struct G { me: Weak<G>, n: i32 } pub fn main() { let g = Rc::new_cyclic(|w| { println!("{} {}", w.strong_count(), w.upgrade().is_none()); G { me: w.clone(), n: 3 } }); println!("{} {} {}", g.me.upgrade().unwrap().n, Rc::strong_count(&g), Rc::weak_count(&g)); } }
mod p11 { use std::rc::Rc; use std::fmt::{Debug, Display}; pub fn main() { let a: Rc<dyn Debug> = Rc::new(vec![1, 2]); println!("{a:?}"); let b: Rc<dyn Display> = Rc::new(3); println!("{b:>3}"); let v: Vec<Rc<dyn Display>> = vec![Rc::new("a"), Rc::new(2.5), Rc::new('c')]; for x in &v { print!("{x};") } println!(); } }
mod p12 { use std::rc::Rc; #[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)] enum V { S(Rc<str>), L(Rc<[V]>), N(i64), Nil } pub fn main() { let v = V::L(vec![V::S("a".into()), V::N(3), V::Nil].into()); let w = v.clone(); println!("{v:?} {} {:?}", v == w, v.cmp(&V::Nil)); if let V::L(l) = &v { for x in l.iter() { match x { V::S(s) => println!("s{s}"), V::N(n) => println!("n{n}"), _ => println!("_") } } } } }
mod p13 { use std::rc::Rc; pub fn main() { let a: Rc<str> = "b".into(); let mut v: Vec<Rc<str>> = vec![a, "a".into(), "c".into()]; v.sort(); println!("{v:?} {}", v.join("-")); } }
mod p14 { use std::rc::Rc; pub fn main() { let a: Rc<str> = "b".into(); let v: Vec<Rc<str>> = vec![a, "a".into()]; println!("{:?} {}", v.iter().max(), v.concat()); } }
mod p15 { use std::rc::Rc; trait T { fn n(&self) -> usize; } impl<'a> T for &'a str { fn n(&self) -> usize { self.len() } } fn f<'a>(s: &'a str) -> Rc<dyn T + 'a> { Rc::new(s) } pub fn main() { let s = String::from("ab"); println!("{}", f(&s).n()); } }
mod p16 { use std::rc::Rc; pub fn main() { let mut a: Rc<[i32]> = Rc::new([1, 2]); if let Some(x) = Rc::get_mut(&mut a) { x[0] = 9; } println!("{a:?}"); let mut s = Rc::new(vec![1]); Rc::get_mut(&mut s).unwrap().push(2); println!("{s:?}"); } }
mod p17 { use std::rc::Rc; use std::cell::RefCell; trait T { fn n(&mut self) -> i32; } struct A(i32); impl T for A { fn n(&mut self) -> i32 { self.0 += 1; self.0 } } pub fn main() { let a: Rc<RefCell<Box<dyn T>>> = Rc::new(RefCell::new(Box::new(A(1)))); println!("{}", a.borrow_mut().n()); } }
mod p18 { use std::rc::Rc; fn f(x: Rc<dyn Fn() -> i32>) -> i32 { x() } fn g(x: &Rc<dyn Fn() -> i32>) -> i32 { x() } fn h<F: Fn() -> i32>(f: F) -> i32 { f() } pub fn main() { let a = Rc::new(|| 4); println!("{}", a()); let b: Rc<dyn Fn() -> i32> = a.clone(); println!("{} {} {} {}", f(b.clone()), g(&b), h(|| b()), h(&*b)); } }
mod p19 { use std::rc::Rc; fn p<T: std::fmt::Debug + ?Sized>(x: Rc<T>) { println!("{x:?} {}", Rc::strong_count(&x)) } pub fn main() { p::<str>("a".into()); p::<[i32]>(vec![1].into()); p(Rc::new(3)); let d: Rc<dyn std::fmt::Debug> = Rc::new(4); p(d); } }
mod p20 { use std::rc::Rc; struct S { n: Rc<str>, f: Rc<dyn Fn(&str) -> String> } pub fn main() { let s = S { n: "z".into(), f: Rc::new(|x| format!("<{x}>")) }; println!("{} {}", (s.f)(&s.n), s.n); let t = S { n: s.n.clone(), f: Rc::clone(&s.f) }; println!("{} {}", Rc::strong_count(&t.n), Rc::strong_count(&s.f)); } }
mod p21 { use std::rc::Rc; pub fn main() { let a: Rc<str> = "x".into(); println!("{}", a == "x".into()); println!("{}", &*a == "x"); println!("{}", *a == *"x"); let s: String = a.to_string(); let t = String::from(&*a); println!("{s}{t}{}", a.to_uppercase()); let c: Rc<str> = a.as_ref().into(); println!("{c}"); } }
mod p22 { use std::rc::Rc; pub fn main() { let a: Rc<[Rc<str>]> = "a b c".split(' ').map(Rc::from).collect(); println!("{a:?}"); let b: Vec<Rc<str>> = "a b".split(' ').map(Rc::<str>::from).collect(); println!("{b:?}"); let o: Option<Rc<str>> = Some("q".into()); println!("{:?} {:?}", o.as_deref(), o); } }
mod p23 { use std::rc::Rc; trait Shape { fn area(&self) -> f64; fn name(&self) -> String { "shape".into() } } #[derive(Clone)] struct Sq(f64); impl Shape for Sq { fn area(&self) -> f64 { self.0 * self.0 } } fn total(v: &[Rc<dyn Shape>]) -> f64 { v.iter().map(|s| s.area()).sum() } pub fn main() { let s = Rc::new(Sq(2.0)); let v: Vec<Rc<dyn Shape>> = vec![s.clone(), s.clone() as Rc<dyn Shape>]; println!("{} {} {}", total(&v), v[0].name(), Rc::strong_count(&s)); let r: &dyn Shape = &*v[0]; println!("{}", r.area()); let q: &dyn Shape = v[1].as_ref(); println!("{}", q.area()); } }
mod p24 { use std::rc::Rc; use std::cell::RefCell; type Cb = Rc<dyn Fn(i32)>; struct Bus { l: RefCell<Vec<Cb>> } impl Bus { fn on(&self, f: impl Fn(i32) + 'static) -> Cb { let f: Cb = Rc::new(f); self.l.borrow_mut().push(Rc::clone(&f)); f } fn fire(&self, n: i32) { let l = self.l.borrow().clone(); for f in l.iter() { f(n) } } } pub fn main() { let b = Bus { l: RefCell::new(vec![]) }; let t = Rc::new(RefCell::new(0)); let u = t.clone(); let f = b.on(move |n| *u.borrow_mut() += n); b.on(|n| println!("got {n}")); b.fire(3); b.fire(4); f(1); println!("{} {}", t.borrow(), Rc::strong_count(&f)); } }
mod p25 { use std::rc::Rc; #[derive(Debug, Clone)] enum List { Cons(i32, Rc<List>), Nil } use List::*; fn sum(l: &List) -> i32 { match l { Cons(x, r) => x + sum(r), Nil => 0 } } pub fn main() { let a = Rc::new(Cons(1, Rc::new(Cons(2, Rc::new(Nil))))); let b = Cons(5, a.clone()); println!("{} {} {:?}", sum(&a), sum(&b), b); } }
mod p26 { use std::rc::{Rc, Weak}; use std::cell::RefCell; struct Node { v: i32, up: RefCell<Weak<Node>>, down: RefCell<Vec<Rc<Node>>> } impl Drop for Node { fn drop(&mut self) { println!("gone {}", self.v) } } pub fn main() { let leaf = Rc::new(Node { v: 3, up: RefCell::new(Weak::new()), down: RefCell::new(vec![]) }); println!("{:?}", leaf.up.borrow().upgrade().map(|p| p.v)); { let b = Rc::new(Node { v: 5, up: RefCell::new(Weak::new()), down: RefCell::new(vec![Rc::clone(&leaf)]) }); *leaf.up.borrow_mut() = Rc::downgrade(&b); println!("{:?} {} {}", leaf.up.borrow().upgrade().map(|p| p.v), Rc::strong_count(&b), Rc::weak_count(&b)); } println!("{:?} {}", leaf.up.borrow().upgrade().map(|p| p.v), Rc::strong_count(&leaf)); } }
mod p27 { use std::rc::Rc; trait T { fn n(&self) -> i32; } impl T for i32 { fn n(&self) -> i32 { *self } } impl<X: T + ?Sized> T for Rc<X> { fn n(&self) -> i32 { (**self).n() + 100 } } fn g<X: T>(x: X) -> i32 { x.n() } pub fn main() { let a: Rc<dyn T> = Rc::new(5); println!("{} {}", g(a.clone()), g(Rc::new(7))); let b: Box<dyn T> = Box::new(a); println!("{}", b.n()); let c: Rc<Box<dyn T>> = Rc::new(b); println!("{}", c.n()); } }
mod p28 { use std::rc::Rc; pub fn main() { let a: Rc<[i32]> = vec![3, 1, 2].into(); let mut v = a.to_vec(); v.sort(); println!("{v:?} {:?} {:?}", a.iter().max(), a.contains(&2)); let b: Vec<i32> = a.iter().copied().filter(|x| *x > 1).collect(); println!("{b:?} {:?}", a.first()); for (i, x) in a.iter().enumerate() { print!("{i}{x} ") } if let [x, ..] = &*a { println!("{x}") } match a[..] { [_, y, _] => println!("{y}"), _ => {} } } }
mod p29 { use std::rc::Rc; struct S<T: ?Sized> { n: i32, r: Rc<T> } pub fn main() { let s: S<str> = S { n: 1, r: "ab".into() }; println!("{} {}", s.n, s.r); let t: S<[u8]> = S { n: 2, r: Rc::from(&b"xy"[..]) }; println!("{} {:?}", t.n, t.r); let c = t.r.clone(); println!("{}", c.len() + Rc::strong_count(&c)); } }
mod p30 { use std::rc::Rc; pub fn main() { let v: Vec<Rc<dyn Fn() -> String>> = (0..3).map(|i| { let f: Rc<dyn Fn() -> String> = Rc::new(move || i.to_string()); f }).collect(); println!("{}", v.iter().map(|f| f()).collect::<Vec<_>>().concat()); let w = v.clone(); drop(v); println!("{}", w[1]()); } }
mod p31 { use std::rc::Rc; pub fn main() { let mut a: Rc<str> = "a".into(); let b = a.clone(); a = "c".into(); println!("{a}{b}{}", Rc::strong_count(&b)); a = b; println!("{a} {}", Rc::strong_count(&a)); let c = std::mem::replace(&mut a, Rc::from("z")); println!("{a}{c}"); let mut o = Some(c); println!("{:?} {o:?}", o.take()); } }
mod p32 { use std::rc::Rc; fn long(a: &Rc<str>, b: &Rc<str>) -> Rc<str> { if a.len() > b.len() { a.clone() } else { Rc::clone(b) } } pub fn main() { let x: Rc<str> = Rc::from("abc"); let y = Rc::from("de"); let z = long(&x, &y); println!("{z} {}", Rc::ptr_eq(&x, &z)); let t = (x, y); println!("{t:?}"); } }
mod p33 { use std::rc::Rc; pub fn main() { let a: Rc<dyn Fn(i32) -> i32 + 'static> = Rc::new(|x| x); let b = move || a(1); println!("{}", b()); println!("{}", b()); } }
mod p34 { use std::rc::Rc; trait T { fn m(&mut self) -> i32; } struct A(i32); impl T for A { fn m(&mut self) -> i32 { self.0 += 1; self.0 } } pub fn main() { let mut a: Rc<dyn T> = Rc::new(A(1)); println!("{:?}", Rc::get_mut(&mut a).map(|x| x.m())); let b = a.clone(); println!("{:?}", Rc::get_mut(&mut a).map(|x| x.m())); } }
mod p35 { use std::rc::Rc; #[derive(Debug, Default, Clone, PartialEq)] struct S { a: Rc<str>, b: Rc<[u8]>, c: Rc<i32>, d: Option<Rc<str>> } pub fn main() { let s = S::default(); let mut t = s.clone(); println!("{s:?} {}", s == t); t.a = "k".into(); println!("{}", s == t); } }
mod p36 { #[derive(PartialEq)] struct A(i32); impl From<i32> for A { fn from(x: i32) -> A { A(x) } } pub fn main() { println!("{}", A(1) == 1.into()); } }
mod p37 { struct A(i32); impl PartialEq for A { fn eq(&self, o: &A) -> bool { self.0 == o.0 } } impl From<i32> for A { fn from(x: i32) -> A { A(x) } } pub fn main() { println!("{}", A(1) == 1.into()); } }
mod p38 { struct A<T>(T); impl<T: PartialEq> PartialEq for A<T> { fn eq(&self, o: &A<T>) -> bool { self.0 == o.0 } } impl From<i32> for A<i32> { fn from(x: i32) -> A<i32> { A(x) } } pub fn main() { println!("{}", A(1) == 1.into()); } }
mod p39 { pub fn main() { let a: Box<str> = "x".into(); println!("{}", a == "x".into()); } }
mod p40 { use std::rc::Rc; pub fn main() { let a: Rc<i32> = Rc::new(1); println!("{}", a == 1.into()); } }
mod p41 { use std::rc::Rc; pub fn main() { let a: Rc<str> = "x".into(); let b: bool = a == "x".into(); println!("{b}"); } }
mod p42 { use std::collections::BTreeSet; pub fn main() { let a: BTreeSet<i32> = [1].into(); println!("{}", a == [1].into()); println!("{}", a == [1].into_iter().collect()); } }
mod p43 { use std::cell::{Cell, RefCell}; #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)] struct S { a: Cell<i32>, b: RefCell<Vec<i32>> } pub fn main() { let s = S { a: Cell::new(1), b: RefCell::new(vec![1]) }; let t = s.clone(); println!("{} {:?}", s == t, s.cmp(&S::default())); t.a.update(|x| x + 1); println!("{} {t:?}", s < t); let c: Cell<i32> = 5.into(); let r: RefCell<i32> = 6.into(); println!("{} {}", c.get(), r.borrow()); } }
mod p44 { pub fn main() { let v: Vec<Box<str>> = vec!["a".into(), "b".into()]; println!("{} {}", v.join("-"), v.concat()); } }
mod p45 { trait T { fn m(&mut self) -> i32; } struct A(i32); impl T for A { fn m(&mut self) -> i32 { self.0 += 1; self.0 } } pub fn main() { let mut a: Box<dyn T> = Box::new(A(1)); println!("{:?}", Some(a.as_mut()).map(|x| x.m())); } }
mod p46 { trait T { fn m(&mut self) -> i32; } struct A(i32); impl T for A { fn m(&mut self) -> i32 { self.0 += 1; self.0 } } fn f(a: &mut dyn T) -> Option<&mut dyn T> { Some(a) } pub fn main() { let mut a = A(1); println!("{:?}", f(&mut a).map(|x| x.m())); if let Some(x) = f(&mut a) { println!("{}", x.m()); } } }
mod p47 { use std::rc::Rc; trait T { fn m(&mut self) -> i32; } struct A(i32); impl T for A { fn m(&mut self) -> i32 { self.0 += 1; self.0 } } pub fn main() { let mut a: Rc<dyn T> = Rc::new(A(1)); if let Some(x) = Rc::get_mut(&mut a) { println!("{}", x.m()); } } }
mod p48 { use std::rc::Rc; pub fn main() { let mut a: Rc<[i32]> = Rc::new([1, 2]); println!("{:?}", Rc::get_mut(&mut a)); let x = Rc::get_mut(&mut a).unwrap(); x[1] = 5; println!("{a:?}"); } }
mod p49 { trait T { fn m(&mut self) -> i32; } impl T for i32 { fn m(&mut self) -> i32 { *self += 1; *self } } pub fn main() { let mut a: Box<dyn T> = Box::new(1); let b = Some(a.as_mut()); let c = b.map(|x| x.m()); println!("{c:?}"); } }
mod p50 { trait T { fn m(&mut self) -> i32; } impl T for i32 { fn m(&mut self) -> i32 { *self += 1; *self } } pub fn main() { let mut a: Box<dyn T> = Box::new(1); let b = a.as_mut(); let c = (|x: &mut dyn T| x.m())(b); println!("{c:?}"); } }
mod p51 { trait T { fn m(&mut self) -> i32; } impl T for i32 { fn m(&mut self) -> i32 { *self += 1; *self } } pub fn main() { let mut a: Box<dyn T> = Box::new(1); let b = a.as_mut(); println!("{}", b.m()); } }
mod p52 { trait T { fn m(&mut self) -> i32; } impl T for i32 { fn m(&mut self) -> i32 { *self += 1; *self } } pub fn main() { let mut a = 1; let b: Option<&mut dyn T> = Some(&mut a); let c = b.map(|x| x.m()); println!("{c:?}"); } }
mod p53 { trait T { fn m(&self) -> i32; } impl T for i32 { fn m(&self) -> i32 { *self } } pub fn main() { let mut a: Box<dyn T> = Box::new(1); let b = Some(a.as_ref()); let c = b.map(|x| x.m()); println!("{c:?}"); } }
mod p54 { trait T { fn m(&self) -> i32; } impl T for i32 { fn m(&self) -> i32 { *self } } pub fn main() { let mut a: Box<dyn T> = Box::new(1); let b = Some(a.as_mut()); let c = b.map(|x| x.m()); println!("{c:?}"); } }
mod p55 { trait T { fn m(&mut self) -> i32; } impl T for i32 { fn m(&mut self) -> i32 { *self += 1; *self } } pub fn main() { let mut a: Box<dyn T> = Box::new(1); let c = Some(a.as_mut()).map(|x| x.m()); println!("{c:?}"); } }
mod p56 { trait T { fn m(&mut self) -> i32; } impl T for i32 { fn m(&mut self) -> i32 { *self += 1; *self } } pub fn main() { let mut a = 1; let c = Some(&mut a as &mut dyn T).map(|x| x.m()); println!("{c:?}"); } }
mod p57 { trait T { fn m(&mut self) -> i32; } impl T for i32 { fn m(&mut self) -> i32 { *self += 1; *self } } pub fn main() { let mut a = 1; println!("{:?}", Some(&mut a as &mut dyn T).map(|x| x.m())); } }
mod p58 { trait T { fn m(&mut self) -> i32; } impl T for i32 { fn m(&mut self) -> i32 { *self += 1; *self } } fn f(a: &mut dyn T) -> Option<&mut dyn T> { Some(a) } pub fn main() { let mut a = 1; println!("{:?}", f(&mut a).map(|x| x.m())); } }
mod p59 { use std::rc::Rc; pub fn main() { let a: Rc<[i32]> = Rc::new([4, 5]); println!("{:?} {:?}", Some(a.as_ref()).map(|x| x.len()), Some(&*a).map(|x| x[0])); let s: Rc<str> = "ab".into(); println!("{:?}", Some(s.as_ref()).map(|x| x.len())); let v = vec![Some(s.as_ref()), None]; println!("{}", v.iter().flatten().map(|s| s.len()).sum::<usize>()); } }
mod p60 { trait T { fn m(&self) -> i32; } impl T for i32 { fn m(&self) -> i32 { *self } } pub fn main() { let v: Vec<Box<dyn T>> = vec![Box::new(1), Box::new(5)]; let b = v.iter().map(|x| x.as_ref()).max_by_key(|x| x.m()); println!("{:?}", b.map(|x| x.m())); let f = |x: &dyn T, y: i32| x.m() + y; println!("{}", v.iter().fold(0, |a, x| f(x.as_ref(), a))); } }
fn main() {
    p0::main();
    p1::main();
    p2::main();
    p3::main();
    p4::main();
    p5::main();
    p6::main();
    p7::main();
    p8::main();
    p9::main();
    p10::main();
    p11::main();
    p12::main();
    p13::main();
    p14::main();
    p15::main();
    p16::main();
    p17::main();
    p18::main();
    p19::main();
    p20::main();
    p21::main();
    p22::main();
    p23::main();
    p24::main();
    p25::main();
    p26::main();
    p27::main();
    p28::main();
    p29::main();
    p30::main();
    p31::main();
    p32::main();
    p33::main();
    p34::main();
    p35::main();
    p36::main();
    p37::main();
    p38::main();
    p39::main();
    p40::main();
    p41::main();
    p42::main();
    p43::main();
    p44::main();
    p45::main();
    p46::main();
    p47::main();
    p48::main();
    p49::main();
    p50::main();
    p51::main();
    p52::main();
    p53::main();
    p54::main();
    p55::main();
    p56::main();
    p57::main();
    p58::main();
    p59::main();
    p60::main();
}
