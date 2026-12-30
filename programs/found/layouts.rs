// Enums without a tag of their own: values that say which variant it is, in a field of the variant with data.
use std::collections::{BTreeMap, HashMap};
use std::rc::{Rc, Weak};
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
enum Kind { Pawn, Knight, King }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
struct Piece { kind: Kind, white: bool }
#[derive(Clone, Debug, PartialEq)]
enum Value { Nil, Int(i64), Float(f64), Text(String), List(Vec<Value>), Flag(bool), Pair(Box<Value>, Box<Value>) }
#[derive(Debug, Clone, PartialEq)]
enum Both { A(String), B(String, u8), C(Box<i32>) }
#[derive(Debug, Clone, PartialEq, PartialOrd)]
enum Many { A(u8, u32), B(bool), C(u32, char), D([u16; 3]), E }
struct D(&'static str);
impl Drop for D { fn drop(&mut self) { println!("drop {}", self.0); } }
enum Single { Only(u32, bool) }
fn show<T: std::fmt::Debug>(x: Option<T>) -> bool { println!("{x:?}"); x.is_some() }
fn flip(o: &mut Option<bool>) { match o { Some(b) => *b = !*b, None => *o = Some(true) } }
fn give(n: i32) -> Option<&'static str> { if n > 0 { Some(&"hello"[..n as usize]) } else { None } }
fn empty<'a>(v: &'a Vec<u32>) -> Option<&'a [u32]> { Some(&v[..]) }
static BOARD: [Option<Piece>; 4] = [None, Some(Piece { kind: Kind::King, white: true }), None, Some(Piece { kind: Kind::Pawn, white: false })];
const C: Option<Option<bool>> = Some(None);
fn main() {
    let mut b = [None; 8];
    b[3] = Some(Piece { kind: Kind::Knight, white: true });
    b[4] = BOARD[1];
    for x in &b { print!("{x:?} "); }
    println!("{}", b[3] == b[4]);
    println!("{:?}", b.iter().filter(|p| p.is_some_and(|p| p.white)).count());
    println!("{:?} {:?} {:?}", C, BOARD, b[3].cmp(&b[4]));
    let mut o = None; flip(&mut o); println!("{o:?}"); flip(&mut o); println!("{o:?} {:?}", o.take()); println!("{o:?}");
    println!("{} {}", show(give(0)), show(give(3)));
    println!("{:?}", empty(&vec![]));
    let v: Vec<()> = vec![(); 3];
    for x in v.iter() { print!("{:?}", Some(x)); }
    println!("{:?} {:?}", v.first(), v.iter().last());
    println!("{:?} {:?} {:?}", Some('a').map(|c| c as u32), None::<char>, Some(Some('\u{10FFFF}')));
    let mut all = vec![Value::Nil, Value::Int(-1), Value::Float(1.5), Value::Text("x".into()), Value::List(vec![Value::Flag(true), Value::Text(String::new())]), Value::Pair(Box::new(Value::Nil), Box::new(Value::Int(7)))];
    let copy = all.clone();
    println!("{all:?} {}", copy == all);
    all[1] = Value::Text("new".into()); all.swap(0, 3);
    println!("{all:?} {}", copy == all);
    let mut both = vec![Both::A("a".into()), Both::B("b".into(), 3), Both::C(Box::new(9))];
    for x in &mut both { match x { Both::A(s) => s.push('!'), Both::B(s, n) => { s.push('?'); *n += 1 } Both::C(b) => **b += 1 } }
    println!("{both:?}");
    let x = both.remove(1); if let Both::B(s, _) = x { println!("{s}"); }
    let many = [Many::A(1, 2), Many::B(true), Many::C(5, 'z'), Many::D([1, 2, 3]), Many::E];
    for a in &many { for b in &many { print!("{:?} ", a.partial_cmp(b)); } }
    println!("{many:?}");
    let t = Some((Box::new(1), D("in pair"), String::from("s")));
    if let Some((b, _, _)) = t { println!("moved {b}"); }
    println!("after");
    let t = Some((D("one"), D("two")));
    if let Some((a, _)) = t { println!("took {}", a.0); }
    println!("after");
    let w: Option<Weak<i32>> = Some(Weak::new()); println!("{}", w.is_some());
    let r = Some(Rc::new(5)); let q = r.clone(); println!("{:?} {}", q, Rc::strong_count(r.as_ref().unwrap()));
    let Single::Only(aa, bb) = Single::Only(4, true); println!("{aa} {bb}");
    let mut m: HashMap<Option<char>, Option<Box<i32>>> = HashMap::new();
    m.insert(None, None); m.insert(Some('x'), Some(Box::new(3))); m.insert(None, Some(Box::new(4)));
    println!("{:?} {:?} {:?}", m.get(&None), m.get(&Some('x')), m.get(&Some('y')));
    let mut t: BTreeMap<Option<Piece>, (u8, Option<String>, u64)> = BTreeMap::new();
    for (i, p) in b.iter().enumerate() { t.insert(*p, (i as u8, (i % 2 == 0).then(|| i.to_string()), i as u64)); }
    println!("{t:?}");
    let r: Result<u32, std::num::ParseIntError> = "x1".parse(); println!("{r:?}");
    let f: Option<fn(i32) -> Option<&'static str>> = Some(give); println!("{:?}", f.unwrap()(2));
    let mut s = Some(String::from("abc")); if let Some(s) = &mut s { s.push('d'); s.clear(); } println!("{s:?}");
    let old = std::mem::replace(&mut s, None); println!("{old:?} {s:?}");
    let nested: Option<Option<Option<bool>>> = Some(Some(None)); println!("{nested:?} {}", nested == Some(None));
    let (d, e): (Option<bool>, Option<Option<char>>) = Default::default(); println!("{d:?} {e:?}");
    let far = (-(std::env::args().count() as i64) - 64) as usize; let list = Some(far); println!("{} {:?}", far == usize::MAX - 64, list);
    let mut t = Some(Some(false)); println!("{:?} {t:?}", t.as_mut().and_then(|x| x.take())); println!("{:?} {t:?}", std::mem::take(&mut t));
    addresses(d.is_some()); numbers(3);
}
// Addresses over addresses, and over a char.
fn addresses(all: bool) {
    let mut late: Option<Result<String, Rc<u32>>> = if all { Some(Err(Rc::new(1))) } else { None }; println!("{:?}", late.take());
    late.insert(Ok(String::from("text"))); println!("{:?} {:?}", late.replace(Err(Rc::new(7))), late.is_none()); println!("{late:?}");
    let mut late: Option<(Result<char, &'static str>, u64, u64, Option<bool>)> = None; println!("{:?}", late.take());
    late.insert((Err("x"), 3, 4, None)); println!("{:?} {:?}", late.replace((Ok('a'), 5, 6, Some(true))), late);
}
// Small enums whose variants have different numbers at the same bytes.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Num { Int(i64), Float(f64), Two(u32, u32), Small(u8, i16), Half(f32), Flag(bool) }
fn add(a: Num, b: Num) -> Num {
    match (a, b) {
        (Num::Int(a), Num::Int(b)) => Num::Int(a.wrapping_add(b)), (Num::Float(a), Num::Float(b)) => Num::Float(a + b),
        (Num::Int(a), Num::Float(b)) | (Num::Float(b), Num::Int(a)) => Num::Float(a as f64 + b), (Num::Two(a, b), Num::Small(c, d)) => Num::Two(b ^ c as u32, a.wrapping_add(d as u32)),
        (Num::Half(a), b) => if a > 9.0 { b } else { Num::Half(a * 2.0) }, (Num::Flag(a), _) => Num::Flag(!a), (_, b) => b,
    }
}
fn numbers(n: usize) {
    let all = [Num::Int(-1), Num::Float(0.5), Num::Two(7, 1 << 31), Num::Small(200, -3), Num::Half(1.5), Num::Flag(true)];
    let mut kept: Vec<(Num, Option<Num>)> = vec![];
    for a in all { let mut s = a; for b in all { for _ in 0..n { s = add(s, b); } kept.push((s, if s == b { None } else { Some(b) })); } }
    println!("{kept:?}");
}
