// A type whose methods have the names of the library's, but give something else.
#[derive(Clone, Debug)]
struct A(i32);
struct Up(i32);
impl Iterator for Up { type Item = i32; fn next(&mut self) -> Option<i32> { if self.0 >= 3 { None } else { self.0 += 1; Some(self.0) } } }
impl A {
    fn enumerate(&self) -> Vec<i32> { vec![self.0, 4] }
    fn char_indices(&self) -> Vec<String> { vec![String::from("a"), String::from("b")] }
    fn iter(&self) -> Up { Up(0) }
    fn iter_mut(&mut self) -> Vec<(i32, i32)> { vec![(1, 2), (3, 4)] }
    fn chars(&self) -> Vec<u8> { vec![7, 8] }
    fn bytes(&self) -> [i64; 2] { [1, 2] }
    fn split(&self) -> Option<i32> { Some(self.0) }
    fn split_whitespace(&self, n: i32) -> std::ops::Range<i32> { 0..n }
    fn lines(&self) -> Vec<(i32, char, bool)> { vec![(1, 'x', true)] }
    fn rev(&self) -> A { A(self.0 + 1) }
    fn step_by(&self, a: i32, b: i32) -> Vec<i32> { vec![a, b] }
    fn into_iter(self) -> Vec<bool> { vec![true, false] }
    fn chunks(&self) -> Vec<i32> { vec![1] }
    fn zip(&self, o: i32) -> Vec<i32> { vec![o] }
    fn position(&self) -> i32 { 9 }
    fn len(&self) -> i32 { -1 }
    fn map(&self, x: i32) -> i32 { x * 2 }
    fn max(&self) -> &str { "max" }
    fn min(&self, a: i32) -> i32 { a }
    fn windows(&self) -> i32 { 2 }
    fn push(&self) -> i32 { 3 }
    fn get(&self, s: &str) -> usize { s.len() }
    fn contains(&self) -> char { 'c' }
    fn is_empty(&self) -> i32 { 5 }
    fn to_string(&self) -> i32 { 6 }
    fn unwrap(&self) -> i32 { 7 }
    fn as_str(&self) -> i32 { 8 }
    fn sort(&self) -> i32 { 9 }
    fn first(&self) -> i32 { 10 }
    fn count(&self) -> &str { "count" }
    fn sum(&self) -> i32 { 11 }
    fn fold(&self) -> i32 { 12 }
    fn collect(&self) -> i32 { 13 }
    fn abs(&self) -> i32 { 14 }
    fn pow(&self) -> i32 { 15 }
    fn take(&self) -> i32 { 16 }
    fn next(&self) -> i32 { 17 }
    fn drain(&self) -> Vec<i32> { vec![18] }
    fn skip(&self) -> Vec<i32> { vec![19] }
    fn filter(&self) -> Vec<i32> { vec![20] }
}
struct P(Vec<(i32, i32)>);
impl P { fn enumerate(&self) -> &Vec<(i32, i32)> { &self.0 } fn char_indices(&self) -> Vec<(char, i32, i32)> { vec![('a', 1, 2)] } }

// The same in traits, on references and in functions for any type.
trait Seq { type Out: IntoIterator<Item = i32>; fn enumerate(&self) -> Self::Out; fn rev(&self) -> i32 { 1 } }
struct B;
impl Seq for B { type Out = Vec<i32>; fn enumerate(&self) -> Vec<i32> { vec![1, 2] } }
struct C;
impl Seq for C { type Out = Option<i32>; fn enumerate(&self) -> Option<i32> { Some(5) } }
fn all<S: Seq>(s: &S) -> i32 { let mut n = s.rev(); for x in s.enumerate() { n += x } for _ in s.enumerate() { n += 1 } n }
trait Named { fn enumerate(self) -> Vec<String>; fn char_indices(self) -> [u8; 2]; }
impl Named for i32 { fn enumerate(self) -> Vec<String> { vec![format!("n{self}")] } fn char_indices(self) -> [u8; 2] { [self as u8, 0] } }
struct It(i32);
impl Iterator for It { type Item = i32; fn next(&mut self) -> Option<i32> { self.0 -= 1; if self.0 < 0 { None } else { Some(self.0) } } }
impl It { fn enumerate(self) -> Vec<i32> { vec![100 + self.0] } fn rev(self) -> std::vec::IntoIter<char> { vec!['r', 's'].into_iter() } fn zip(self, n: i32) -> i32 { n } fn position(&mut self, n: i32) -> i32 { n + self.0 } }
struct W { of: Vec<(usize, i32)> }
impl W { fn enumerate(&self) -> std::slice::Iter<'_, (usize, i32)> { self.of.iter() } }
fn more() {
    println!("{} {}", all(&B), all(&C));
    for s in 5.enumerate() { println!("{s}"); }
    for s in 5.char_indices() { println!("{s}"); }
    for s in It(3).enumerate() { println!("{s}"); }
    for s in It(3).rev() { println!("{s}"); }
    for (i, s) in It(3).rev().enumerate() { println!("{i} {s}"); }
    println!("{} {}", It(1).zip(4), It(2).position(5));
    let w = W { of: vec![(3, 4), (5, 6)] };
    for p in w.enumerate() { println!("{} {}", p.0, p.1); let q: &(usize, i32) = p; println!("{q:?}"); }
    for &(a, b) in w.enumerate() { println!("{a} {b}"); }
    for (a, b) in w.enumerate() { println!("{a} {b}"); }
    for p in w.enumerate().rev() { println!("{p:?}"); }
    for (i, p) in w.enumerate().enumerate() { println!("{i} {p:?}"); }
    for p in w.enumerate().enumerate() { println!("{p:?}"); }
}
fn main() {
    let mut a = A(3);
    for n in a.enumerate() { println!("{n}"); }
    for mut n in a.enumerate() { n += 1; println!("{n}"); }
    for _ in a.enumerate() { println!("_"); }
    for &n in &a.enumerate() { println!("{n}"); }
    for n in a.enumerate().iter() { println!("{n}"); }
    for n in a.char_indices() { println!("{n}"); }
    for n in a.char_indices().into_iter().rev() { println!("{n}"); }
    for n in a.rev().enumerate() { println!("{n}"); }
    for (i, n) in a.enumerate().into_iter().enumerate() { println!("{i} {n}"); }
    for p in a.enumerate().into_iter().enumerate() { println!("{p:?}"); }
    for n in a.iter() { println!("{n}"); }
    for n in a.iter().enumerate() { println!("{n:?}"); }
    for (x, y) in a.iter_mut() { println!("{x} {y}"); }
    for p in a.iter_mut() { println!("{p:?}"); }
    for n in a.chars() { println!("{n}"); }
    for n in a.bytes() { println!("{n}"); }
    for n in a.split() { println!("{n}"); }
    for n in a.split_whitespace(2) { println!("{n}"); }
    for (x, y, z) in a.lines() { println!("{x} {y} {z}"); }
    for n in a.step_by(5, 6) { println!("{n}"); }
    for n in a.chunks() { println!("{n}"); }
    for n in a.zip(4) { println!("{n}"); }
    for n in a.drain() { println!("{n}"); }
    for n in a.skip() { println!("{n}"); }
    for n in a.filter() { println!("{n}"); }
    for p in P(vec![(1, 2)]).enumerate() { println!("{p:?} {}", p.0); }
    for (x, y) in P(vec![(1, 2)]).enumerate() { println!("{x} {y}"); }
    for p in P(vec![]).char_indices() { println!("{p:?}"); }
    for _ in P(vec![]).char_indices() { println!("_"); }
    for (c, x, y) in P(vec![]).char_indices() { println!("{c} {x} {y}"); }
    let l = a.enumerate().len() + a.enumerate().iter().position(|x| *x == 4).unwrap();
    println!("{l} {} {} {} {} {} {} {} {}", a.position(), a.len(), a.map(2), a.max(), a.min(3), a.windows(), a.push(), a.get("four"));
    println!("{} {} {} {} {} {} {} {}", a.contains(), a.is_empty(), a.to_string(), a.unwrap(), a.as_str(), a.sort(), a.first(), a.count());
    println!("{} {} {} {} {} {} {}", a.sum(), a.fold(), a.collect(), a.abs(), a.pow(), a.take(), a.next());
    for n in a.clone().into_iter() { println!("{n}"); }
    let v: Vec<i32> = a.enumerate().into_iter().map(|x| x + 1).collect();
    println!("{v:?}");
    more();
    let v = vec![1, 2];
    for p in v.iter().enumerate() { println!("{p:?}"); }
    for mut p in v.into_iter().enumerate() { p.0 += 1; println!("{p:?}"); }
}
