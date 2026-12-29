#!/usr/bin/env python3
"""panics.py PON [GROUP..]: library operations with a panic at each drop, clone, comparison and call, against rustc.
V=1 shows the outputs. rustc's answers are kept in W.
Rust leaves open: the state of a slice after a panic in a sort (vec 31-33), the order of a HashMap (hash 8). Of a value that is
already in the return place Rust drops nothing (make 18, iter 8, 17, 36). Trees made of many entries have another shape (btree)."""
import sys,os,subprocess,hashlib,json
from concurrent.futures import ThreadPoolExecutor
import tempfile
W=os.environ.get('W') or tempfile.gettempdir()+'/pon-panics'; os.makedirs(W,exist_ok=True)
PRE='''
use std::cell::RefCell; use std::rc::Rc; use std::collections::*; use std::fmt::Debug;
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};
static N: AtomicI32 = AtomicI32::new(0);
fn tick(s: &str) { if N.fetch_sub(1, Relaxed) == 1 { println!("! {s}"); panic!("tick") } }
#[derive(Debug)] struct D(i32);
impl Drop for D { fn drop(&mut self) { println!("d{}", self.0); tick("drop") } }
impl Clone for D { fn clone(&self) -> D { println!("c{}", self.0); tick("clone"); D(self.0 + 100) } }
impl PartialEq for D { fn eq(&self, o: &D) -> bool { tick("eq"); self.0 == o.0 } } impl Eq for D {}
impl PartialOrd for D { fn partial_cmp(&self, o: &D) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } }
impl Ord for D { fn cmp(&self, o: &D) -> std::cmp::Ordering { tick("cmp"); self.0.cmp(&o.0) } }
impl std::hash::Hash for D { fn hash<H: std::hash::Hasher>(&self, h: &mut H) { tick("hash"); self.0.hash(h) } }
struct Look<T: Debug>(Rc<RefCell<T>>); impl<T: Debug> Drop for Look<T> { fn drop(&mut self) { println!("sees {:?}", self.0.borrow()) } }
fn ds(a: &[i32]) -> Vec<D> { a.iter().map(|x| D(*x)).collect() }
fn on<T: Debug, R>(x: T, f: impl FnOnce(&mut T) -> R) -> R { let r = Rc::new(RefCell::new(x)); let _l = Look(r.clone()); let k: i32 = std::env::args().nth(2).unwrap().parse().unwrap(); N.store(k, Relaxed); let y = f(&mut *r.borrow_mut()); println!("after"); y }
struct It(Vec<i32>, usize, D); impl Iterator for It { type Item = D; fn next(&mut self) -> Option<D> { tick("next"); self.1 += 1; self.0.get(self.1 - 1).map(|x| D(*x)) } }
fn it(a: &[i32]) -> It { It(a.to_vec(), 0, D(50)) }
#[derive(Clone, Debug)] struct P { a: D, b: i32, c: D, d: String, e: D }
#[derive(Clone, Debug)] enum E { A(D, D), B { x: D, y: Vec<D> }, C }
'''

PRE+="""
fn mk(n: i32) -> D { tick("mk"); D(n) }
fn two(a: D, b: D) -> D { tick("two"); D(a.0 + b.0) }
fn three(a: D, b: D, c: D) -> (D, D) { tick("three"); drop(b); tick("mid"); (a, c) }
fn pass(a: D) -> D { tick("pass"); a }
fn look(a: &D) -> i32 { tick("look"); a.0 }
fn res(a: D, bad: bool) -> Result<D, D> { tick("res"); if bad { Err(a) } else { Ok(a) } }
fn opt(a: D, bad: bool) -> Option<D> { tick("opt"); if bad { None } else { Some(a) } }
struct Q { a: D, b: D, c: D, n: i32 }
struct W { q: Q, s: String, d: D } impl Drop for W { fn drop(&mut self) { println!("W{}", self.d.0); tick("dropW") } }
struct G<T> { t: T, u: D } impl<T> G<T> { fn into(self) -> T { tick("into"); self.t } fn map<U>(self, f: impl FnOnce(T) -> U) -> G<U> { G { t: f(self.t), u: self.u } } }
impl std::ops::Add for D { type Output = D; fn add(self, o: D) -> D { tick("add"); D(self.0 + o.0) } }
impl std::ops::AddAssign for D { fn add_assign(&mut self, o: D) { tick("addassign"); self.0 += o.0 } }
impl std::ops::Neg for D { type Output = D; fn neg(self) -> D { tick("neg"); D(-self.0) } }
impl std::ops::Index<usize> for Q { type Output = D; fn index(&self, i: usize) -> &D { tick("index"); if i == 0 { &self.a } else { &self.b } } }
impl std::fmt::Display for D { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { tick("fmt"); write!(f, "<{}>", self.0) } }
struct Df(D); impl std::ops::Deref for Df { type Target = D; fn deref(&self) -> &D { tick("deref"); &self.0 } }
trait T1 { fn go(&self) -> D; fn eat(&self) -> D; } impl T1 for D { fn go(&self) -> D { tick("go"); D(self.0 + 1) } fn eat(&self) -> D { tick("eat"); D(self.0 + 2) } } impl T1 for Q { fn go(&self) -> D { tick("goQ"); D(self.n) } fn eat(&self) -> D { tick("eatQ"); mk(self.b.0) } }
fn q() -> Q { Q { a: mk(1), b: mk(2), c: mk(3), n: 4 } }
fn w() -> W { W { q: q(), s: String::from("s"), d: mk(5) } }
fn tryit(n: i32) -> Result<D, D> { let a = mk(1); let b = res(mk(2), n == 1)?; let c = { let t = mk(3); res(two(t, b), n == 2)? }; let v = vec![mk(4), res(mk(5), n == 3)?, mk(6)]; let [x, y] = [res(mk(7), n == 4)?, a]; drop(x); Ok(two(c, y)) }
fn tryo(n: i32) -> Option<Q> { let a = opt(mk(1), n == 1)?; Some(Q { a, b: opt(mk(2), n == 2)?, c: { let z = mk(9); opt(mk(3), n == 3)? }, n: 1 }) }
fn rec(n: i32, d: D) -> D { let e = mk(n); if n == 0 { return pass(d) } let r = rec(n - 1, two(d, mk(1))); drop(e); r }
fn early(n: i32) -> D { let a = mk(1); for i in 0..3 { let b = mk(10 + i); if i == n { return b } let c = mk(20 + i); if i + 1 == n { return a } if i + 2 == n { drop(a); return c } } mk(99) }
fn flags(n: i32) -> i32 { let a = mk(1); let b; let c = mk(3); if n & 1 == 1 { drop(a); b = mk(2); } else { b = a; } tick("flags"); if n & 2 == 2 { drop(c) } let s = look(&b); tick("end"); s }
fn idx(v: &[i32], i: usize) -> i32 { v[i] }
fn holder<'a>(a: &'a D, b: D) -> &'a D { tick("holder"); a }
fn retw() -> D { let w = w(); let l = mk(8); D(look(&w.d) + look(&l)) }
fn inout(mut a: D) -> D { a = mk(2); a.0 += 1; let old = std::mem::replace(&mut a, mk(3)); tick("io"); old }
fn cl(n: i32) -> impl FnOnce(D) -> D { let d = mk(n); move |e| { tick("cl"); two(d, e) } }
fn clm(n: i32) -> impl FnMut(i32) -> i32 { let d = mk(n); let mut last = mk(0); move |x| { last = mk(x); tick("clm"); d.0 + last.0 } }
fn bx(n: i32) -> Box<dyn FnOnce() -> D> { let d = mk(n); let e = mk(n + 1); Box::new(move || { tick("bx"); drop(e); d }) }
"""
G={}
def one(l): return [f'on(1, |v| {{ {x} }});' for x in l]
G['expr']=one(['drop(two(mk(1), mk(2)))','drop(two(two(mk(1), mk(2)), two(mk(3), mk(4))))','drop(three(mk(1), pass(mk(2)), two(mk(3), mk(4))))','let q = q(); tick("e");','let q = Q { b: mk(7), ..q() }; tick("e");','let q0 = q(); let q = Q { b: mk(7), c: mk(8), ..q0 }; tick("e");','let w = w(); tick("e");','let t = (mk(1), mk(2), [mk(3), mk(4)], Some(mk(5))); tick("e");','let t = [mk(1), mk(2), mk(3), mk(4), mk(5), mk(6)]; tick("e");','let t = [(mk(1), 1u8), (mk(2), 2)]; let [(a, _), b] = t; drop(a); tick("e");','drop(mk(1) + mk(2) + -mk(3))','let mut a = mk(1); a += mk(2); a += mk(3) + mk(4); tick("e");','let x = look(&mk(1)) + look(&two(mk(2), mk(3))); println!("{x}");','let a = mk(1); let x = holder(&a, mk(2)).0; tick("e");','let q = q(); let x = look(&q[0]) + look(&q[1]); tick("e");','let a = Df(mk(1)); look(&a); println!("{}", a.0.0);','println!("{} {} {}", mk(1), two(mk(2), mk(3)), 5);','let s = format!("{}{}", mk(1), mk(2)); tick("e"); println!("{s}");','let mut a = mk(1); a = mk(2); a = pass(a); a = two(a, mk(3)); tick("e");','let mut q = q(); q.b = mk(9); q.a = pass(q.a); tick("e"); let Q { a, c, .. } = q; drop(c); tick("f");','let mut q = q(); drop(q.b); tick("e"); q.b = mk(6); tick("f"); let r = q; tick("g");','let mut v = vec![mk(1), mk(2)]; v[0] = mk(3); v[1] = two(std::mem::replace(&mut v[0], mk(4)), mk(5)); tick("e");','let v = vec![mk(1), two(mk(2), mk(3)), mk(4), pass(mk(5)), mk(6)]; tick("e");','let b = Box::new(q()); let q = *b; drop(q.a); tick("e");','let b: Box<dyn T1> = Box::new(mk(1)); let c = b.go(); let d = b.eat(); tick("e");','let b: Vec<Box<dyn T1>> = vec![Box::new(mk(1)), Box::new(q()), Box::new(mk(2))]; for x in b { let g = x.go(); let e = x.eat(); tick("e"); }','let g = G { t: mk(1), u: mk(2) }; let h = g.map(|d| two(d, mk(3))); let t = h.into(); tick("e");','let g = G { t: vec![mk(1), mk(2)], u: mk(3) }.map(|v| { tick("m"); v.into_iter().map(pass).collect::<Vec<_>>() }); let v = g.into(); tick("e");','let a = mk(1); let a = two(a, mk(2)); let a = Some(a); tick("e");','let _ = mk(1); let _x = mk(2); let _ = (mk(3), mk(4)); tick("e");','let r = &mk(1); let s = &Q { a: mk(2), b: mk(3), c: mk(4), n: 1 }; tick("e"); println!("{}", r.0 + s.n);','let x = { let a = mk(1); let b = mk(2); look(&a) + look(&b) } + look(&mk(3)); println!("{x}");','let p = (mk(1), mk(2)); let (a, b) = p; let q = (b, a); drop(q.1); tick("e");','let mut a = [mk(1), mk(2), mk(3)]; a[1] = mk(4); let i = look(&a[0]) as usize; a[i] = mk(5); tick("e");','let c = std::cell::RefCell::new(vec![mk(1)]); c.borrow_mut().push(mk(2)); c.borrow_mut()[0] = mk(3); tick("e");','let r = std::rc::Rc::new(q()); let s = r.clone(); tick("e"); drop(r); tick("f"); let q = Rc::try_unwrap(s).ok().unwrap(); drop(q.b); tick("g");','let mut s = Some(mk(1)); if let Some(d) = &mut s { *d = mk(2) } s = s.map(|d| two(d, mk(3))); let d = s.take().unwrap(); tick("e");','let p: Rc<[D]> = Rc::from(&vec![mk(7), mk(8)][..]);','let p = pass(two(D(1), D(2))); let z = (D(3), look(&D(4))); let y = two(D(5), D(6)).0;','let z = [D(1), D(look(&D(2)))]; let y = Some(D(look(&D(3)))); let x = vec![D(look(&D(4))), D(look(&D(5)))]; tick("e");'])
G['flow']=one(['drop(tryit(0))','drop(tryit(1))','drop(tryit(2))','drop(tryit(3))','drop(tryit(4))','drop(tryo(0))','drop(tryo(1))','drop(tryo(2))','drop(tryo(3))','drop(rec(4, mk(50)))','drop(early(0))','drop(early(1))','drop(early(2))','drop(early(9))','flags(0);','flags(1);','flags(2);','flags(3);','drop(retw())','drop(inout(mk(1)))',
 'let mut n = 0; let x = loop { let a = mk(n); n += 1; if n == 3 { break a } let b = mk(10 + n); }; tick("e");','let x = \'o: loop { let a = mk(1); for i in 0..3 { let b = mk(i); let c = mk(i + 10); if i == 1 { break \'o two(a, c) } } }; tick("e");','let x = \'b: { let a = mk(1); if look(&a) == 1 { break \'b two(a, mk(2)) } mk(3) }; tick("e");','let mut v = vec![mk(1), mk(2), mk(3)]; while let Some(d) = v.pop() { let e = pass(d); if e.0 == 2 { continue } tick("e"); }','for (i, d) in vec![mk(1), mk(2), mk(3)].into_iter().enumerate() { let e = mk(i as i32); if i == 1 { continue } let f = two(d, e); tick("e"); }','for d in [mk(1), mk(2), mk(3), mk(4)] { if d.0 == 2 { continue } if look(&d) == 3 { break } }','let mut a = mk(0); for i in 1..4 { a = two(a, mk(i)); } tick("e");','let mut a = None; for i in 1..4 { a = Some(mk(i)); if i == 2 { a = None } } tick("e");','match (mk(1), mk(2)) { (a, b) if look(&a) == 5 => drop(b), (a, b) if { tick("g"); b.0 == 2 } => { drop(a); tick("e") } (a, _) => drop(a) }','match res(mk(1), true) { Ok(a) => drop(a), Err(e) if look(&e) == 3 => {}, Err(e) => { let f = pass(e); tick("e") } }','let Some(d) = opt(mk(1), false) else { return }; tick("e");','let Ok(d) = res(mk(1), true) else { tick("else"); return }; tick("e");','if let Some(d) = opt(mk(1), false) && look(&d) == 1 && let Ok(e) = res(mk(2), false) { tick("e"); }','if look(&mk(1)) == 1 { let a = mk(2); tick("e"); } else { mk(3); }','while look(&mk(1)) == 2 {} let x = if look(&mk(1)) == 1 { mk(2) } else { mk(3) }; tick("e");','match look(&mk(1)) { 1 => { let a = mk(2); tick("e") } _ => {} }','match &mk(1) { d => { let a = mk(2); tick("e") } }','let f = cl(1); let g = cl(2); drop(f(mk(3))); tick("e");','let mut f = clm(1); f(5); f(6); tick("e");','let f = bx(1); let g = bx(5); drop(f()); tick("e");','let d = mk(1); let e = mk(2); let f = move || { let x = &d; look(x) + look(&e) }; f(); f(); drop(f); tick("e");','let mut v: Vec<Box<dyn FnMut() -> i32>> = vec![]; for i in 0..3 { let d = mk(i); v.push(Box::new(move || { tick("c"); d.0 })) } for f in &mut v { f(); } tick("e");','let v: Vec<D> = (0..5).map(|i| { let a = mk(i); let b = mk(i + 10); if i == 2 { a } else { b } }).collect(); tick("e");','let a = mk(1); let s: i32 = [1, 2, 3].iter().map(|x| { let t = mk(*x); look(&t) + look(&a) }).sum(); println!("{s}");','let r: Result<Vec<D>, D> = (0..4).map(|i| res(mk(i), i == 2)).collect(); tick("e");','let a = mk(1); let n = std::env::args().count() as i32; println!("{}", idx(&[1, 2, 3], n as usize)); let b = mk(2); println!("{}", 10 / (n - 3)); ','let v = vec![mk(1), mk(2)]; let n = std::env::args().count(); { let w = mk(3); let s: &[D] = &v[..n]; tick("e"); }','let v = vec![mk(1)]; let r = std::cell::RefCell::new(mk(2)); let a = r.borrow_mut(); let w = mk(3); let b = r.borrow_mut();','let v = vec![mk(1)]; let x: Option<i32> = std::env::args().nth(9).map(|x| 1); let w = mk(3); x.unwrap();','let v = vec![mk(1)]; let x: Result<i32, _> = "z".parse::<i32>(); let w = mk(3); x.expect("no");','let v = mk(1); let mut n = std::env::args().count() as u8; for i in 0..200 { let t = D(i); if i > 2 { n = n.checked_mul(9).unwrap(); } std::mem::forget(t); }'])

PRE+="""
#[derive(Debug)] struct Z; impl Drop for Z { fn drop(&mut self) { println!("Z"); tick("dropZ") } } impl Clone for Z { fn clone(&self) -> Z { tick("cloneZ"); Z } }
#[derive(Debug, Clone)] struct Big { a: [u64; 9], d: D, s: String }
#[derive(Debug, Clone)] enum En { A(D), B(String, D), C }
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)] struct Key { d: D, n: i32 }
fn key(i: i32) -> Key { Key { d: D(i), n: i } }
"""
EL={'Z':'Z','TS':'(D(i), format!("s{i}"))','OD':'if i % 3 == 0 { None } else { Some(D(i)) }','BD':'Box::new(D(i))','RD':'Rc::new(D(i))','A2':'[D(i), D(i + 10)]','VD':'vec![D(i), D(i + 10)]','BIG':'Big { a: [i as u64; 9], d: D(i), s: String::from("x") }','EN':'if i == 2 { En::C } else if i % 2 == 0 { En::A(D(i)) } else { En::B(String::from("q"), D(i)) }'}
OPS=['v.clear()','v.truncate(2)','{ let mut n = 0; v.retain(|_| { tick("f"); n += 1; n % 2 == 0 }) }','{ let mut n = 0; v.dedup_by(|_, _| { tick("f"); n += 1; n % 3 != 0 }) }','{ let mut d = v.drain(1..4); d.next(); tick("m"); }','v.insert(1, m(9))','drop(v.remove(1))','drop(v.swap_remove(0))','drop(v.clone())','v.extend((7..10).map(|i| { tick("f"); m(i) }))','v.resize(7, m(9))','v.resize(2, m(9))','drop(std::mem::take(v).into_iter().map(|x| { tick("f"); (x, 1u8) }).collect::<Vec<_>>())','drop(std::mem::take(v).into_iter().map(|x| { tick("f"); drop(x); 1u8 }).collect::<Vec<_>>())','drop(std::mem::take(v).into_iter().rev().skip(1).step_by(2).collect::<Vec<_>>())','drop(VecDeque::from(std::mem::take(v)))','{ let w = v.split_off(2); tick("m"); drop(w) }','drop(vec![m(8); 3])','{ let mut n = 0; for x in std::mem::take(v) { tick("f"); n += 1; if n == 3 { break } } }','drop(v.iter().cloned().collect::<Vec<_>>())','{ v[1] = m(9); let y = std::mem::replace(&mut v[2], m(8)); tick("m"); }','{ let mut q: VecDeque<_> = std::mem::take(v).into_iter().collect(); q.rotate_left(2); q.push_front(m(9)); q.truncate(3); tick("m"); q.clear(); }','{ let b = std::mem::take(v).into_boxed_slice(); let c = b.clone(); tick("m"); }','{ let a = [m(1), m(2), m(3)]; let b = a.clone(); let [x, y, z] = b; drop(y); tick("m"); }','{ let mut o = Some(m(1)); o = Some(m(2)); let p = o.replace(m(3)); tick("m"); o = None; }','{ let mut h = HashMap::new(); for i in 0..3 { h.insert(1, m(i)); } h.retain(|_, _| { tick("f"); false }); h.insert(2, m(5)); drop(h.remove(&2)); h.insert(3, m(6)); }','{ let mut h: BTreeMap<i32, _> = (0..4).map(|i| (i, m(i))).collect(); h.insert(1, m(9)); h.retain(|k, _| { tick("f"); k % 2 == 0 }); let c = h.clone(); drop(h.pop_first()); }','{ let (a, b): (Vec<_>, Vec<_>) = std::mem::take(v).into_iter().enumerate().partition(|p| { tick("f"); p.0 % 2 == 0 }); tick("m"); }','drop(v.chunks(2).map(|c| { tick("f"); c.to_vec() }).collect::<Vec<_>>())','{ let r: Result<Vec<_>, String> = std::mem::take(v).into_iter().enumerate().map(|(i, x)| { tick("f"); if i == 3 { Err(String::from("e")) } else { Ok(x) } }).collect(); drop(r) }']
for n,e in EL.items():
    import re as _r; G['t'+n]=[_r.sub(r'\bm\(',f'm_{n}(',f'on((1..6).map(m_{n}).collect::<Vec<_>>(), |v| {x});') for x in OPS]
TYS={'Z':'Z','TS':'(D, String)','OD':'Option<D>','BD':'Box<D>','RD':'Rc<D>','A2':'[D; 2]','VD':'Vec<D>','BIG':'Big','EN':'En'}
for n in EL: PRE+=f'fn m_{n}(i: i32) -> {TYS[n]} {{ {EL[n]} }}\n'
G['key']=one(['let mut h = HashMap::new(); for i in [1, 2, 1, 3] { h.insert(key(i), D(i + 20)); } tick("m"); h.remove(&key(2)); h.remove(&key(1)); h.remove(&key(3));','let mut h = HashSet::new(); h.insert(key(1)); h.insert(key(1)); let b = h.contains(&key(1)); h.remove(&key(1)); println!("{b}");','let mut h = BTreeMap::new(); for i in [3, 1, 2, 1, 4] { h.insert(key(i), D(i + 20)); } tick("m"); h.remove(&key(2)); let x = h.entry(key(1)).or_insert(D(90)).0; drop(h);','let mut h = BTreeSet::new(); for i in [3, 1, 2] { h.insert(key(i)); } let f = h.first().unwrap().n; let r: Vec<Key> = h.into_iter().rev().collect(); println!("{f}");','let mut h = BinaryHeap::new(); for i in [3, 1, 4, 2] { h.push(std::cmp::Reverse(D(i))); } while let Some(x) = h.pop() { tick("m"); if x.0.0 == 3 { break } }','let mut h = BinaryHeap::new(); for i in [3, 1, 4, 2] { h.push((i, D(i))); } let v = h.into_sorted_vec(); tick("m");','let mut h: BinaryHeap<(D, i32)> = [(D(2), 1), (D(2), 0), (D(1), 5)].into(); h.pop(); h.push((D(7), 1)); tick("m");','let v = vec![key(3), key(1), key(2)]; let m = v.iter().max().unwrap().n; let c = v.contains(&key(2)); println!("{m} {c}");','let mut v = vec![key(3), key(1), key(2)]; v.sort_by(|a, b| a.n.cmp(&b.n)); let i = v.binary_search_by(|k| { tick("f"); k.n.cmp(&2) }); println!("{i:?}");','let v: Vec<D> = ds(&[1, 2, 3]); let w = ds(&[1, 2, 4]); println!("{} {}", v == w, v < w);','let a = (D(1), Some(D(2))); let b = (D(1), Some(D(3))); println!("{} {:?}", a == b, a.cmp(&b));','let mut m: HashMap<i32, Vec<D>> = HashMap::new(); for i in 0..4 { m.entry(1).or_default().push(mk(i)); } if let Some(v) = m.get_mut(&1) { v.retain(|d| { tick("f"); d.0 > 1 }); } drop(m.remove(&1));','let mut m: HashMap<i32, D> = HashMap::new(); m.insert(1, D(1)); if let std::collections::hash_map::Entry::Occupied(mut e) = m.entry(1) { let o = e.insert(mk(2)); tick("m"); e.remove(); }','let mut it = ds(&[1, 2, 3, 4]).into_iter().peekable(); while let Some(d) = it.next() { if let Some(n) = it.peek() { tick("p"); if n.0 == 3 { break } } let e = d; }','let v = ds(&[1, 2, 3, 4]); let mut z = v.into_iter().zip(it(&[7, 8, 9])); while let Some((a, b)) = z.next() { let c = two(a, b); }','let s: Vec<String> = ds(&[1, 2, 3]).into_iter().map(|d| format!("{}-{d}", d.0)).collect(); println!("{}", s.join(","));','let mut s = String::from("abc"); let d = mk(1); s.retain(|c| { tick("f"); c != \'b\' }); s.extend(["x", "y"].iter().map(|x| { tick("g"); *x })); println!("{s}");','let mut v = ds(&[4, 2, 3, 1]); v.sort_by_key(|d| { tick("f"); d.0 }); let w: Vec<&D> = v.iter().collect(); println!("{}", w.len());','let x: Vec<Vec<D>> = vec![ds(&[1]), ds(&[2, 3]), vec![]]; let f: Vec<D> = x.into_iter().flatten().collect(); let g: Vec<D> = f.into_iter().flat_map(|d| [mk(d.0 + 5), d]).collect(); tick("m");'])
K=int(os.environ.get('K','26'))
def run(c,t=60):
    try: p=subprocess.run(c,capture_output=True,timeout=t,stdin=subprocess.DEVNULL); return p.returncode,p.stdout.decode('utf8','replace'),p.stderr.decode('utf8','replace')
    except subprocess.TimeoutExpired: return 'timeout','',''
def src(cases): return PRE+''.join(f'fn case{i}() {{ {c} }}\n' for i,c in enumerate(cases))+'fn main() { match std::env::args().nth(1).unwrap().parse::<usize>().unwrap() { '+' '.join(f'{i} => case{i}(),' for i in range(len(cases)))+' _ => {} } }\n'
def rust(g,cases):
    s=src(cases); f=f'{W}/{g}.rs'; h=hashlib.sha256((s+str(K)).encode()).hexdigest()[:16]; a=f'{W}/{h}.json'
    open(f,'w').write(s)
    if os.path.exists(a): return json.load(open(a))
    r=run(['rustc','--edition','2024','-Awarnings','-Cdebuginfo=0',f,'-o',f'{W}/{g}.r'],120)
    if r[0]: print(g,'rustc',r[2][:3000]); sys.exit(1)
    with ThreadPoolExecutor(3) as e: out=list(e.map(lambda x: run([f'{W}/{g}.r',str(x[0]),str(x[1])],10)[:2],[(i,k) for i in range(len(cases)) for k in range(K)]))
    out=[list(o) for o in out]; json.dump(out,open(a,'w')); os.remove(f'{W}/{g}.r'); return out
def main():
    pon=sys.argv[1]
    for g in sys.argv[2:] or list(G):
        cases=G[g]; want=rust(g,cases); ok=list(range(len(cases)))
        # Cases that Pon refuses go away one by one.
        while 1:
            open(f'{W}/{g}.p.rs','w').write(src([c if i in ok else '' for i,c in enumerate(cases)]))
            r=run([pon,'check','--no-daemon',f'{W}/{g}.p.rs'])
            if r[0]==0: break
            import re
            lines=open(f'{W}/{g}.p.rs').read().split('\n'); bad={int(m[1]) for l in re.findall(r'p\.rs:(\d+):',r[1]+r[2]) if (m:=re.match(r'fn case(\d+)\(',lines[int(l)-1]))}&set(ok)
            if not bad: print(g,'check',(r[1]+r[2])[:1500]); return
            for i in sorted(bad): m=re.search(r'(error\[.*)\n.*p\.rs:%d:'%next(n for n,l in enumerate(lines,1) if l.startswith(f'fn case{i}(')),r[1]+r[2]); print(f'  {g} {i} refused: {(m[1] if m else "")[:90]} | {cases[i][:110]}')
            ok=[i for i in ok if i not in bad]
        for mode in ([],['--release']):
            exe=f'{W}/{g}.p{len(mode)}'
            if os.path.exists(exe): os.remove(exe)
            r=run([pon,'build','--no-daemon',*mode,f'{W}/{g}.p.rs','-o',exe],100)
            if r[0]: print(g,mode,'build',(r[1]+r[2])[:1500]); continue
            jobs=[(i,k) for i in ok for k in range(K)]
            with ThreadPoolExecutor(3) as e: got=list(e.map(lambda x: list(run([exe,str(x[0]),str(x[1])],10)[:2]),jobs))
            wrong={}
            for (i,k),o in zip(jobs,got):
                if o!=want[i*K+k]: wrong.setdefault(i,[]).append((k,want[i*K+k],o))
            print(g,'release' if mode else 'debug',f'{len(ok)} of {len(cases)} cases, {len(wrong)} differ')
            for i,l in wrong.items():
                if mode and not os.environ.get('V'): print('   ',i,[x[0] for x in l]); continue
                k,a,b=l[0]; print(f'  {i} at {[x[0] for x in l]}: {cases[i][-120:]}\n      rust {a[0]} {" ".join(a[1].split(chr(10)))[-230:]}\n      pon  {b[0]} {" ".join(b[1].split(chr(10)))[-230:]}')
            os.remove(exe)
main()
