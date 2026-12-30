// Typical: matrices, vectors with operators, shapes, nodes that share each other.
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::ops::{Index, IndexMut, Add, Mul, AddAssign, Neg, Sub};
#[derive(Debug, Clone, PartialEq)]
struct Matrix<const R: usize, const C: usize> { d: [[f64; C]; R] }
impl<const R: usize, const C: usize> Matrix<R, C> {
    const ZERO: Self = Matrix { d: [[0.0; C]; R] };
    fn from_fn(f: impl Fn(usize, usize) -> f64) -> Self { let mut m = Self::ZERO; for r in 0..R { for c in 0..C { m.d[r][c] = f(r, c) } } m }
    fn transpose(&self) -> Matrix<C, R> { Matrix::from_fn(|r, c| self.d[c][r]) }
}
impl<const R: usize, const C: usize> Index<(usize, usize)> for Matrix<R, C> { type Output = f64; fn index(&self, (r, c): (usize, usize)) -> &f64 { &self.d[r][c] } }
impl<const R: usize, const C: usize> IndexMut<(usize, usize)> for Matrix<R, C> { fn index_mut(&mut self, (r, c): (usize, usize)) -> &mut f64 { &mut self.d[r][c] } }
impl<const R: usize, const K: usize, const C: usize> Mul<&Matrix<K, C>> for &Matrix<R, K> { type Output = Matrix<R, C>; fn mul(self, o: &Matrix<K, C>) -> Matrix<R, C> { Matrix::from_fn(|r, c| (0..K).map(|k| self[(r, k)] * o[(k, c)]).sum()) } }
#[derive(Debug, Default, Clone, Copy, PartialEq, PartialOrd)]
struct V2 { x: f32, y: f32 }
impl Add for V2 { type Output = V2; fn add(self, o: V2) -> V2 { V2 { x: self.x + o.x, y: self.y + o.y } } }
impl Sub for V2 { type Output = V2; fn sub(self, o: V2) -> V2 { self + -o } }
impl Neg for V2 { type Output = V2; fn neg(self) -> V2 { V2 { x: -self.x, y: -self.y } } }
impl Mul<f32> for V2 { type Output = V2; fn mul(self, k: f32) -> V2 { V2 { x: self.x * k, y: self.y * k } } }
impl AddAssign for V2 { fn add_assign(&mut self, o: V2) { *self = *self + o } }
impl std::iter::Sum for V2 { fn sum<I: Iterator<Item = V2>>(i: I) -> V2 { i.fold(V2::default(), |a, b| a + b) } }
trait Shape { fn area(&self) -> f64; fn name(&self) -> String { std::any::type_name::<Self>().rsplit("::").next().unwrap().to_owned() } }
struct Circle(f64); struct Rect { w: f64, h: f64 }
impl Shape for Circle { fn area(&self) -> f64 { std::f64::consts::PI * self.0.powi(2) } }
impl Shape for Rect { fn area(&self) -> f64 { self.w * self.h } fn name(&self) -> String { "rect".into() } }
#[derive(Debug)]
struct Node { name: String, parent: RefCell<Weak<Node>>, kids: RefCell<Vec<Rc<Node>>> }
impl Node {
    fn new(name: impl Into<String>) -> Rc<Node> { Rc::new(Node { name: name.into(), parent: RefCell::new(Weak::new()), kids: RefCell::default() }) }
    fn add(this: &Rc<Self>, kid: Rc<Node>) { *kid.parent.borrow_mut() = Rc::downgrade(this); this.kids.borrow_mut().push(kid) }
    fn path(&self) -> String { match self.parent.borrow().upgrade() { Some(p) => format!("{}/{}", p.path(), self.name), None => self.name.clone() } }
    fn depth_first(&self, f: &mut dyn FnMut(&Node, usize), depth: usize) { f(self, depth); self.kids.borrow().iter().for_each(|k| k.depth_first(f, depth + 1)) }
}
struct Bus<'a> { subs: HashMap<String, Vec<Box<dyn FnMut(&str) + 'a>>> }
impl<'a> Bus<'a> {
    fn on<F>(&mut self, t: &str, f: F) -> &mut Self where F: FnMut(&str) + 'a { self.subs.entry(t.to_owned()).or_insert_with(Vec::new).push(Box::new(f)); self }
    fn emit(&mut self, t: &str, m: &str) -> usize { self.subs.get_mut(t).map(|v| { v.iter_mut().for_each(|f| f(m)); v.len() }).unwrap_or(0) }
}
struct Rng(u64);
impl Rng { fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 } fn range(&mut self, r: std::ops::Range<u64>) -> u64 { r.start + self.next() % (r.end - r.start) } }
fn shuffle<T>(v: &mut [T], rng: &mut Rng) { for i in (1..v.len()).rev() { v.swap(i, rng.range(0..i as u64 + 1) as usize) } }
fn main() {
    let a = Matrix::<2, 3>::from_fn(|r, c| (r * 3 + c) as f64);
    let mut p = &a * &a.transpose();
    p[(0, 0)] += 0.5;
    println!("{p:?} {}", p == p.transpose());
    let vs = [V2 { x: 1.0, y: 2.0 }, V2 { x: -3.5, y: 0.25 }];
    let mut t: V2 = vs.iter().copied().sum();
    t += vs[0] * 2.0 - vs[1];
    println!("{t:?} {:?}", vs[0].partial_cmp(&vs[1]));
    let shapes: Vec<Box<dyn Shape>> = vec![Box::new(Circle(1.5)), Box::new(Rect { w: 2.0, h: 3.5 })];
    let big = shapes.iter().max_by(|a, b| a.area().total_cmp(&b.area())).unwrap();
    println!("{} {:.3} total {:.2}", big.name(), big.area(), shapes.iter().map(|s| s.area()).sum::<f64>());
    let root = Node::new("root");
    let usr = Node::new("usr");
    Node::add(&root, usr.clone());
    Node::add(&usr, Node::new("bin"));
    Node::add(&root, Node::new(String::from("etc")));
    root.depth_first(&mut |n, d| println!("{:indent$}{} ({})", "", n.name, n.path(), indent = d * 2), 0);
    println!("{} {}", Rc::strong_count(&usr), Rc::weak_count(&root));
    let log = RefCell::new(vec![]);
    let mut count = 0;
    { let mut bus = Bus { subs: HashMap::new() }; bus.on("a", |m| log.borrow_mut().push(m.to_uppercase())).on("a", |_| count += 1); println!("{} {}", bus.emit("a", "hey"), bus.emit("b", "x")); }
    println!("{:?} {count}", log.into_inner());
    let mut rng = Rng(0x2545F4914F6CDD1D);
    let mut deck: Vec<u8> = (1..=10).collect();
    shuffle(&mut deck, &mut rng);
    println!("{deck:?}");
    deck.sort_unstable_by_key(|x| std::cmp::Reverse(*x));
    let (even, odd): (Vec<u8>, Vec<u8>) = deck.iter().partition(|x| *x % 2 == 0);
    println!("{even:?} {odd:?} {:?}", deck.chunks(3).map(|c| c.iter().map(|x| *x as u32).sum::<u32>()).collect::<Vec<_>>());
}
