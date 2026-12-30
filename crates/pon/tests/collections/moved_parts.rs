//! Parts of values with a `drop` of the program are moved away on some paths.
use std::collections::*;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("  d{}", self.0) } }
struct Z; impl Drop for Z { fn drop(&mut self) { println!("  z") } }
struct P { a: D, b: D, s: String }
struct N { p: P, x: Option<D>, y: [D; 3] }
enum E { A(D), B(D, D), C { d: D, s: String }, U }
struct W { d: D, next: Option<Box<W>> }
fn d(i: i32) -> D { D(i) }
fn p(i: i32) -> P { P { a: D(i), b: D(i + 1), s: format!("s{i}") } }
fn n(i: i32) -> N { N { p: p(i), x: Some(D(i + 2)), y: [D(i + 3), D(i + 4), D(i + 5)] } }
fn eat<T>(_t: T) { println!("  eat") }
fn whole(c: bool) { let x = d(1); if c { eat(x) } println!("  end") }
fn part(c: bool) { let x = p(10); if c { eat(x.a) } println!("  end") }
fn deep(c: i32) { let x = n(20); if c == 1 { eat(x.p.b) } else if c == 2 { eat(x.x) } else if c == 3 { let [_, m, _] = x.y; eat(m) } else if c == 4 { eat(x.p) } println!("  end") }
fn again(k: i32) { let mut x = p(30); for i in 0..k { if i % 2 == 0 { eat(x.a); x.a = d(40 + i) } else { x = p(50 + i) } } println!("  end") }
fn late(c: bool) { let x; if c { x = d(60); println!("  {}", x.0) } let y: D; if !c { y = d(61); eat(y) } println!("  end") }
fn boxes(c: i32) { let b = Box::new(p(70)); if c == 1 { eat(b.a) } else if c == 2 { let q = *b; eat(q.b) } else if c == 3 { eat(b) } println!("  end") }
fn list(c: i32) { let w = Box::new(W { d: d(80), next: Some(Box::new(W { d: d(81), next: Some(Box::new(W { d: d(82), next: None })) })) });
    if c == 1 { eat(w.next) } else if c == 2 { eat(w.d) } else if c == 3 { let W { d: q, next } = *w; let r = *next.unwrap(); eat(r.next); eat(q) } println!("  end") }
fn choice(e: E) { match e { E::A(x) => eat(x), E::B(x, _) => eat(x), E::C { s, .. } => println!("  {s}"), E::U => {} } println!("  end") }
fn choice2(e: E, c: bool) { match e { E::A(x) if c => eat(x), E::B(_, y) if !c => eat(y), E::C { d, s } => { eat(s); eat(d) } ref o => println!("  {}", matches!(o, E::U)) } println!("  end") }
fn opt(c: i32) { let mut o = Some(d(90)); if c == 1 { eat(o.unwrap()); o = None } else if c == 2 { if let Some(x) = o { eat(x) } o = Some(d(91)) } else if c == 3 { eat(o.take()) } println!("  {}", o.is_some()) }
fn res(c: i32) -> Result<D, D> { let r: Result<D, D> = if c % 2 == 0 { Ok(d(100)) } else { Err(d(101)) }; if c > 3 { return r } let v = r?; println!("  got"); if c == 2 { return Err(v) } Ok(v) }
fn looped(k: i32) { let mut keep = vec![]; for i in 0..k { let x = p(110 + i * 10); if i == 1 { continue } if i == 2 { keep.push(x.b); continue } if i == 3 { eat(x); break } println!("  bottom") } println!("  {}", keep.len()) }
fn clos(c: i32) { let x = p(150); let y = d(152); let f = move || { let z = x; if c == 1 { eat(z.a) } eat(y) }; if c < 2 { f() } println!("  end") }
fn tup(c: i32) { let t = (d(160), d(161), (d(162), 5)); if c == 1 { let (a, _, (b, _)) = t; eat(b); eat(a) } else if c == 2 { eat(t.2.0) } else if c == 3 { let (_, ref r, _) = t; println!("  {}", r.0) } println!("  end") }
fn zs() { let z = [Z, Z]; let v = vec![Z, Z]; println!("  {}", v.len()); let mut i = v.into_iter(); eat(i.next()); eat(z); println!("  end") }
fn vecs() { let v = vec![d(180), d(181), d(182), d(183)]; let mut i = v.into_iter(); eat(i.next()); eat(i.next_back()); println!("  mid"); let j = i; println!("  {}", j.len());
    let a = [d(184), d(185), d(186)]; let mut i = a.into_iter(); eat(i.next()); let k = i; println!("  {}", k.len()); drop(k);
    for x in [d(187), d(188), d(189)] { if x.0 == 188 { break } println!("  in") }
    for x in vec![d(190), d(191), d(192)] { if x.0 == 191 { break } println!("  in") } println!("  end") }
fn maps() { let mut m = HashMap::new(); m.insert(1, d(200)); if let Some(o) = m.insert(1, d(201)) { eat(o) } eat(m.remove(&1)); println!("  {}", m.len());
    let mut b = BTreeMap::new(); for i in 0..5 { b.insert(i, d(210 + i)); } eat(b.remove(&3)); let mut i = b.into_iter(); eat(i.next()); println!("  end") }
fn replace() { let mut x = d(220); let y = std::mem::replace(&mut x, d(221)); eat(y); std::mem::swap(&mut x, &mut d(222)); println!("  {}", x.0); let mut v = vec![d(223), d(224), d(225)]; v.swap(0, 2); eat(v.remove(0)); eat(v.swap_remove(0)); v[0] = d(226); v.insert(0, d(227)); v.truncate(1); println!("  end") }
fn arr() { let a: [D; 3] = std::array::from_fn(|i| d(230 + i as i32)); let b = a.map(|x| { println!("  m{}", x.0); D(x.0 + 10) }); let [x, .., z] = b; eat(z); eat(x); println!("  end") }
fn main() {
    println!("whole(true)"); let _ = whole(true); println!("whole(false)"); let _ = whole(false); println!("part(true)"); let _ = part(true); println!("part(false)"); let _ = part(false); println!("deep(0)"); let _ = deep(0); println!("deep(1)"); let _ = deep(1); println!("deep(2)"); let _ = deep(2); println!("deep(3)"); let _ = deep(3); println!("deep(4)"); let _ = deep(4); println!("again(0)"); let _ = again(0); println!("again(1)"); let _ = again(1); println!("again(4)"); let _ = again(4); println!("late(true)"); let _ = late(true); println!("late(false)"); let _ = late(false); println!("boxes(0)"); let _ = boxes(0); println!("boxes(1)"); let _ = boxes(1); println!("boxes(2)"); let _ = boxes(2); println!("boxes(3)"); let _ = boxes(3); println!("list(0)"); let _ = list(0); println!("list(1)"); let _ = list(1); println!("list(2)"); let _ = list(2); println!("list(3)"); let _ = list(3);
    println!("choice(E::A(d(1)))"); let _ = choice(E::A(d(1))); println!("choice(E::B(d(1), d(2)))"); let _ = choice(E::B(d(1), d(2))); println!("choice(E::C {{ d: d(1), s: 'c'.into() }})"); let _ = choice(E::C { d: d(1), s: "c".into() }); println!("choice(E::U)"); let _ = choice(E::U);
    for c in [true, false] { println!("choice2(E::A(d(1)), c)"); let _ = choice2(E::A(d(1)), c); println!("choice2(E::B(d(1), d(2)), c)"); let _ = choice2(E::B(d(1), d(2)), c); println!("choice2(E::C {{ d: d(1), s: 'c'.into() }}, c)"); let _ = choice2(E::C { d: d(1), s: "c".into() }, c); println!("choice2(E::U, c)"); let _ = choice2(E::U, c); }
    println!("opt(0)"); let _ = opt(0); println!("opt(1)"); let _ = opt(1); println!("opt(2)"); let _ = opt(2); println!("opt(3)"); let _ = opt(3); println!("res(0)"); let _ = res(0); println!("res(1)"); let _ = res(1); println!("res(2)"); let _ = res(2); println!("res(4)"); let _ = res(4); println!("res(5)"); let _ = res(5); println!("looped(5)"); let _ = looped(5); println!("clos(0)"); let _ = clos(0); println!("clos(1)"); let _ = clos(1); println!("clos(2)"); let _ = clos(2); println!("tup(0)"); let _ = tup(0); println!("tup(1)"); let _ = tup(1); println!("tup(2)"); let _ = tup(2); println!("tup(3)"); let _ = tup(3); println!("zs()"); let _ = zs(); println!("vecs()"); let _ = vecs(); println!("maps()"); let _ = maps(); println!("replace()"); let _ = replace(); println!("arr()"); let _ = arr();
}
