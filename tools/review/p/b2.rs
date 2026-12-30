// drops: right payload only; partial moves; take/replace/swap; self-referring assignments
use std::rc::Rc; use std::cell::{Cell, RefCell};
#[derive(Debug, Clone, PartialEq)] struct D(&'static str); impl Drop for D { fn drop(&mut self) { println!("  drop {}", self.0); } }
#[derive(Debug)] enum E { A(D, bool), B(Box<D>, u8), C(String, D), F(Rc<D>), G, H([D; 2]) }
#[derive(Debug)] enum M { X(Box<D>), Y(Box<D>), Z(Vec<D>, bool), W }
#[derive(Debug)] enum List { Cons(D, Box<List>), Nil }
#[derive(Debug)] enum Tree { Leaf, Node(Box<Tree>, i32, Box<Tree>) }
fn mk(i: u32) -> E { match i { 0 => E::A(D("a"), true), 1 => E::B(Box::new(D("b")), 7), 2 => E::C("c".into(), D("c")), 3 => E::F(Rc::new(D("f"))), 4 => E::G, _ => E::H([D("h1"), D("h2")]) } }
fn part(e: E, c: bool) { match e { E::A(d, true) if c => println!("moved {d:?}"), E::B(b, _) => { let d = *b; println!("un {}", d.0) } E::C(s, _) => println!("s {s}"), E::H([x, _]) => println!("x {x:?}"), other => println!("o {other:?}") } println!("  end part"); }
fn next(e: E) -> E { match e { E::A(d, b) => E::C(b.to_string(), d), E::B(b, n) => E::A(*b, n > 3), E::C(_, d) => E::B(Box::new(d), 9), E::F(r) => match Rc::try_unwrap(r) { Ok(d) => E::A(d, false), Err(r) => E::F(r) }, E::G => E::H([D("n1"), D("n2")]), E::H([a, b]) => { drop(b); E::A(a, true) } } }
fn insert(t: Tree, x: i32) -> Tree { match t { Tree::Leaf => Tree::Node(Box::new(Tree::Leaf), x, Box::new(Tree::Leaf)), Tree::Node(l, v, r) => if x < v { Tree::Node(Box::new(insert(*l, x)), v, r) } else { Tree::Node(l, v, Box::new(insert(*r, x))) } } }
fn main() {
    for i in 0..6 { println!("{i}"); part(mk(i), true); part(mk(i), false); let mut e = mk(i); for _ in 0..4 { e = next(e); println!(" {e:?}"); } }
    let mut a = [mk(0), mk(1), mk(2)]; a.swap(0, 2); println!("{a:?}"); a[1] = E::G; let old = std::mem::replace(&mut a[0], mk(5)); println!("{old:?} {a:?}"); drop(a); println!("gone"); drop(old);
    let mut m = M::X(Box::new(D("x"))); m = match m { M::X(b) => M::Y(b), o => o }; println!("{m:?}"); if let M::Y(b) = &mut m { **b = D("y"); } let k = m; println!("{k:?}"); m = M::Z(vec![D("z1"), D("z2")], true); if let M::Z(v, b) = &mut m { v.pop(); *b = !*b; } println!("{m:?}"); m = M::W; println!("{m:?}");
    let mut o = Some(D("o")); { let p = o.take(); println!("{p:?}"); } o = Some(D("o2")); o = o.map(|d| { let _k = d; D("o3") }); println!("{o:?}"); let q = o.replace(D("o4")); println!("{q:?}"); std::mem::swap(&mut o, &mut Some(D("sw"))); println!("{o:?}");
    let mut oo = Some(Some(D("oo"))); if let Some(x) = &mut oo { x.take(); } println!("{oo:?}"); oo = None; println!("{oo:?}");
    let mut s = Some(Some(String::from("deep"))); s = Some(s.unwrap().map(|x| x + "er")); println!("{s:?}"); let t = s; println!("{t:?}");
    let l = List::Cons(D("1"), Box::new(List::Cons(D("2"), Box::new(List::Nil)))); if let List::Cons(d, rest) = l { println!("{d:?}"); if let List::Cons(ref e, _) = *rest { println!("{e:?}"); } }
    let mut t = Tree::Leaf; for x in [5, 2, 8, 1, 9] { t = insert(t, x); } println!("{t:?}");
    let v: Vec<Option<D>> = vec![Some(D("v1")), None, Some(D("v2"))]; for (i, x) in v.into_iter().enumerate() { if i == 1 { println!("{x:?}"); continue } let Some(d) = x else { continue }; println!("it {d:?}"); if i == 2 { break } }
    let big: [Option<D>; 20] = std::array::from_fn(|i| if i % 7 == 0 { Some(D("big")) } else { None }); let b2 = big; println!("{}", b2.iter().flatten().count()); let c = Cell::new(Some(true)); c.set(None); println!("{:?}", c.get());
    let mixed: [E; 20] = std::array::from_fn(|i| mk(i as u32 % 6)); let kept = mixed; println!("kept"); drop(kept);
    let r = RefCell::new(Some(D("rc"))); if let Some(d) = r.borrow_mut().as_mut() { d.0 = "rc2"; } let g = r.borrow_mut().take(); println!("{g:?} {:?}", r);
    let mut cond = std::env::args().count(); let z = Some((D("p"), D("q"), Box::new(3))); if let Some((p, _, b)) = z { if cond > 5 { drop(p) } cond += *b; } println!("{cond}");
    let y = mk(2); if cond > 100 { drop(y) } let e = mk(0); let f = move || if let E::A(d, _) = e { d.0.len() } else { 0 }; println!("{}", f()); println!("end");
}
