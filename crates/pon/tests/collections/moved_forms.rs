//! Moves in many forms: closures, labels, let-else, `?`, Rc, RefCell, functions of mem, slices.
use std::rc::Rc; use std::cell::{RefCell, Cell}; use std::collections::*;
#[derive(Debug, PartialEq, Clone)] struct D(u8); impl Drop for D { fn drop(&mut self) { println!("  d{}", self.0) } }
#[derive(Debug)] struct Big { a: [u64; 6], b: D, c: Vec<D> } impl Drop for Big { fn drop(&mut self) { println!("  big{}", self.a[0]) } }
#[derive(Default)] struct Empty; impl Drop for Empty { fn drop(&mut self) { println!("  empty") } }
enum Loud { A(u8), B(String), C } impl Drop for Loud { fn drop(&mut self) { println!("  loud{}", match self { Loud::A(x) => *x as usize, Loud::B(s) => s.len(), Loud::C => 99 }) } }
struct G<T> { x: T, y: T, n: i32 }
struct R<'a>(&'a Cell<i32>); impl Drop for R<'_> { fn drop(&mut self) { self.0.set(self.0.get() + 1) } }
fn d(i: u8) -> D { D(i) }
fn eat<T>(_: T) { println!("  eat") }
fn big(i: u64) -> Big { Big { a: [i; 6], b: d(i as u8), c: vec![d(i as u8 + 1)] } }
fn give(g: G<D>, k: i32) -> D { if k == 0 { g.x } else if k == 1 { g.y } else { let G { x, y, .. } = g; if k == 2 { drop(x); y } else { drop(y); x } } }
fn gen_<T>(g: G<T>, c: bool) -> Option<T> { if c { return Some(g.y) } let q = g.x; drop(g.y); Some(q) }
fn labels(k: i32) { let g = G { x: d(1), y: d(2), n: k }; 'a: loop { let h = G { x: d(3), y: d(4), n: 0 }; loop { if k == 0 { eat(h.x); break 'a } if k == 1 { eat(g.x); break 'a } if k == 2 { eat(h); eat(g.y); break 'a } break } if h.n == g.n { continue } break } println!("  end") }
fn letelse(o: Option<(D, D)>) -> u8 { let Some((a, b)) = o else { println!("  none"); return 0 }; drop(b); a.0 }
fn whiles() { let mut v = vec![Some(d(1)), None, Some(d(2)), Some(d(3))]; while let Some(o) = v.pop() { let Some(x) = o else { continue }; if x.0 == 2 { eat(x) } else { println!("  keep") } } }
fn tryit(r: Result<(D, i32), String>) -> Result<D, String> { let (x, n) = r?; if n > 1 { Err(format!("e{n}"))? } Ok(x) }
fn cond(k: i32) { let a; let b; if k > 0 { a = d(1); if k > 1 { b = d(2); eat(b) } else { b = d(3); println!("  {}", b.0) } eat(a) } println!("  end") }
fn shadow() { let x = d(1); let x = G { x, y: d(2), n: 0 }; let x = x.y; println!("  {}", x.0) }
fn assign() { let mut g = G { x: d(1), y: d(2), n: 0 }; g.x = d(3); let t = g.x; g.x = d(4); eat(t); g = G { x: d(5), y: d(6), n: 1 }; eat(g.y); g.y = d(7); println!("  {}", g.n); let mut b = Box::new(d(8)); *b = d(9); let c = *b; b = Box::new(d(10)); eat(c); println!("  {}", b.0) }
fn loops() { let mut last = None; for i in 0..3 { let x = d(i); if i == 1 { last = Some(x); continue } println!("  body") } println!("  {:?}", last.as_ref().map(|d| d.0)); let mut cur = d(20); for i in 0..3 { let old = cur; cur = d(21 + i); if i == 1 { eat(old) } } println!("  end") }
fn shared() { let r = Rc::new(d(1)); let q = r.clone(); eat(r); println!("  {:?}", Rc::try_unwrap(q).map(|x| x.0)); let c = RefCell::new(d(2)); let o = c.replace(d(3)); eat(o); eat(c.into_inner()); let c = Cell::new(d(4)); eat(c.replace(d(5))); let n = Cell::new(0); { let _a = R(&n); let b = R(&n); eat(b); let _c = [R(&n), R(&n)]; } println!("  {}", n.get()) }
fn enums() { let l = [Loud::A(1), Loud::B("xyz".into()), Loud::C]; for x in l { if matches!(x, Loud::B(_)) { eat(x) } } let v = vec![Empty, Empty]; eat(v.into_iter().count()); let b: Box<dyn Fn() -> usize> = { let e = Empty; let l = Loud::A(7); Box::new(move || { let _ = &e; let _ = &l; 1 }) }; println!("  {}", b()) }
fn bigs() { let b = big(10); let v = vec![big(20), big(30)]; for x in v { println!("  {}", x.a[5]); if x.a[0] == 20 { eat(x) } } let a = [b, big(40)]; let [p, q] = a; eat(q); println!("  {:?}", p.b) }
fn sorts() { let mut v: Vec<D> = [5, 3, 9, 1].into_iter().map(d).collect(); v.sort_by(|a, b| a.0.cmp(&b.0)); println!("  {:?}", v); v.retain(|x| x.0 != 3); v.dedup_by(|a, b| a.0 / 2 == b.0 / 2 + 2); let w = v.split_off(1); eat(v); let t: Vec<D> = w.iter().cloned().collect(); println!("  {}", t == w); let s = t.into_boxed_slice(); println!("  {}", s.len()) }
fn strs() { let t = (String::from("a"), d(1), String::from("b")); let (a, x, _) = t; println!("  {a}{}", x.0); let u = (d(2), vec![d(3)]); eat(u.1); println!("  end") }
fn queue() { let mut q: VecDeque<D> = (1..6).map(d).collect(); q.rotate_left(2); eat(q.pop_front()); q.truncate(2); let mut b: BTreeMap<u8, D> = (1..20).map(|i| (i, d(i))).collect(); b.retain(|k, _| k % 5 == 0); let hi = b.split_off(&10); println!("  {} {}", b.len(), hi.len()); let mut h: HashMap<u8, D> = HashMap::new(); h.insert(1, d(50)); h.entry(1).and_modify(|x| x.0 += 1).or_insert(d(52)); for (_, x) in h.drain() { eat(x) } }
fn closures(k: i32) { let g = G { x: d(1), y: d(2), n: k }; let f = move |c: bool| if c { Some(g.x) } else { None }; eat(f(k == 1)); let z = d(3); let once: Box<dyn FnOnce() -> D> = Box::new(move || z); if k == 0 { eat(once()) } let w = G { x: d(4), y: d(5), n: 0 }; let h = || { let a = w.x; a.0 }; println!("  {}", h()); println!("  end") }
fn main() {
    for k in 0..4 { println!("give{k}"); let x = give(G { x: d(1), y: d(2), n: 0 }, k); println!("  {}", x.0); println!("labels{k}"); labels(k); println!("cond{k}"); cond(k) }
    println!("gen"); eat(gen_(G { x: d(1), y: d(2), n: 0 }, true)); eat(gen_(G { x: d(1), y: d(2), n: 0 }, false)); eat(gen_(G { x: vec![d(3)], y: vec![], n: 0 }, false));
    println!("letelse"); println!("  {} {}", letelse(None), letelse(Some((d(1), d(2)))));
    println!("whiles"); whiles(); println!("try"); println!("  {:?} {:?} {:?}", tryit(Err("x".into())), tryit(Ok((d(1), 1))), tryit(Ok((d(2), 2))));
    println!("shadow"); shadow(); println!("assign"); assign(); println!("loops"); loops(); println!("shared"); shared(); println!("enums"); enums(); println!("bigs"); bigs(); println!("sorts"); sorts(); println!("strs"); strs(); println!("queue"); queue(); println!("closures"); closures(0); closures(1);
}
