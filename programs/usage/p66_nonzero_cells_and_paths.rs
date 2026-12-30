use std::borrow::BorrowMut;
use std::cell::{Cell, Ref, RefCell, RefMut};
use std::collections::HashMap;
use std::iter::{self, FusedIterator};
use std::num::{NonZero, NonZeroU32};
use std::path::{Path, PathBuf};
struct Count(u32);
impl Iterator for Count { type Item = u32; fn next(&mut self) -> Option<u32> { if self.0 == 0 { None } else { self.0 -= 1; Some(self.0) } } }
impl FusedIterator for Count {}
fn all<I: FusedIterator<Item = u32>>(i: I) -> u32 { i.sum() }
fn fill<B: BorrowMut<[i32]>>(mut b: B) -> i32 { let s = b.borrow_mut(); s[0] = 9; s.iter().sum() }
fn id(n: NonZero<u32>) -> NonZeroU32 { n }
struct Two { a: String, b: Vec<i32>, c: Option<u8> }
fn main() {
    println!("{} {} {}", all(Count(4)), all(vec![1, 2].into_iter().map(|x| x * 2)), all([1u32, 2].iter().copied().chain(Count(2)).filter(|x| x % 2 == 0)));
    println!("{:?}", iter::chain([1, 2], vec![3]).collect::<Vec<_>>());
    println!("{} {} {}", fill(vec![1, 2]), fill([1, 2, 3]), { let mut v = vec![4, 5]; fill(&mut v[..]) + v[0] });
    let s = String::from_iter(['a', 'b']); let t = String::from_iter(vec!["x", "y"]); let v = Vec::from_iter(0..3); let w: Vec<u8> = Vec::default();
    println!("{s} {t} {v:?} {w:?} {:?} {:?}", String::default(), Vec::<char>::from_iter("abc".chars()));
    let m: HashMap<i32, String> = HashMap::from_iter([(1, "a".to_string())]); println!("{:?} {:?}", m.get(&1).cloned().unwrap_or_default(), m.get(&2).map_or_else(String::default, |s| s.clone()));
    let r: Result<&i32, String> = v.get(1).ok_or("no".into()); println!("{:?} {:?}", r.clone().copied(), r.cloned());
    let c = RefCell::new(Two { a: "x".into(), b: vec![1, 2], c: None });
    { let (a, b) = Ref::map_split(c.borrow(), |t| (&t.a, &t.b)); let d = Ref::clone(&b); drop(b); println!("{a} {d:?} {}", c.try_borrow_mut().is_err()); drop(a); println!("{}", c.try_borrow_mut().is_err()); }
    println!("{}", c.try_borrow_mut().is_ok());
    match Ref::filter_map(c.borrow(), |t| t.c.as_ref()) { Ok(_) => println!("some"), Err(r) => println!("none {}", r.a) }
    c.borrow_mut().c = Some(3);
    match RefMut::filter_map(c.borrow_mut(), |t| t.c.as_mut()) { Ok(mut x) => { *x += 1; println!("{x} {}", c.try_borrow().is_err()) } Err(_) => println!("none") }
    println!("{:?} {}", c.borrow().c, c.try_borrow_mut().is_ok());
    let mut n = 3; let z = Cell::from_mut(&mut n); z.set(z.get() + 1); z.set(z.get() * 2); println!("{n}");
    for p in ["a/b.tar.gz", ".config.toml", ".bashrc", "x", "/", "a/..", "a.b/c"] { println!("{:?} {:?}", Path::new(p).file_prefix(), PathBuf::from(p).file_prefix()) }
    println!("{} {:?} {}", b'\n'.escape_ascii(), std::ascii::escape_default(b'a').map(|b| b as char).collect::<String>(), std::ascii::escape_default(200));
    let x: NonZero<u32> = NonZero::<u32>::new(5).unwrap(); println!("{} {:?} {}", x, id(x), NonZero::<u8>::MAX);
    let y: Option<NonZero<i64>> = NonZero::new(-3i64); println!("{y:?} {:?}", NonZero::new(0u8)); let g = NonZero::new(7usize).unwrap(); println!("{}", g.get() + 1);
    let mut s = String::new(); println!("{:?} {:?}", s.try_reserve(10), s.try_reserve(usize::MAX).is_err());
    println!("{:?} {:?}", Some(&mut 5).copied(), Some(&mut 6).cloned());
}
