// Types that lead to each other in a circle and are first met as arguments, in functions, statics and closures.
use std::{rc::Rc, cell::RefCell, collections::BTreeMap};
#[derive(Debug, Clone)] enum A { B(Vec<B>), C(Option<Box<C>>), N(bool) }
#[derive(Debug, Clone)] enum B { A(Box<A>), D(BTreeMap<u8, Option<C>>), N(u8), E }
#[derive(Debug, Clone)] struct C { a: Option<A>, b: Result<Vec<B>, bool>, d: Option<Rc<RefCell<Option<D>>>> }
#[derive(Debug, Clone)] struct D { up: Vec<Option<C>>, flag: Option<Option<bool>>, own: (A, Option<char>) }
struct Many<T, const N: usize>([Option<T>; N]);
const fn a(x: Option<u8>, y: bool) -> usize { match x { Some(9) => 2 + y as usize, _ => 1 } }
fn made(n: usize) -> Option<D> { (n > 0).then(|| D { up: vec![None, Some(C { a: Some(A::N(n % 2 == 0)), b: if n % 2 == 0 { Err(true) } else { Ok(vec![B::E, B::N(n as u8)]) }, d: Some(Rc::new(RefCell::new(made(n - 1)))) })], flag: [None, Some(None), Some(Some(false)), Some(Some(true))][n % 4], own: (A::C(None), if n % 2 == 1 { Some('z') } else { None }) }) }
fn main() {
    let e: Many<D, { a(Some(9), true) }> = Many([None, None, None]); println!("{}", e.0.len());
    let d = made(5);
    println!("{d:?}");
    let f = |x: &Option<D>| x.as_ref().map(|d| (d.up.len(), d.flag, d.own.1));
    println!("{:?} {:?}", f(&d), f(&None));
    let m: Many<D, 3> = Many([made(1), None, made(2)]);
    for x in m.0.iter().flatten() { let mut y = x.clone(); y.own.0 = A::B(vec![B::A(Box::new(A::N(true))), B::D(BTreeMap::from([(3, None), (4, x.up[1].clone())]))]); y.flag = Some(None); println!("{y:?}") }
}
