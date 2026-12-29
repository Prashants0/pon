//! The library runs code of the program: `next`, `next_back`, `size_hint`, `clone`, `drop`. This prints each
//! call, so the order and the number must be those of Rust.
use std::collections::*;

struct D(i32);
impl Drop for D { fn drop(&mut self) { print!("~{} ", self.0) } }
impl Clone for D { fn clone(&self) -> D { print!("c{} ", self.0); D(self.0 + 100) } }
/// Counts up to `end`, says `low` of what is left, and gives two more after its end.
struct It { name: char, at: i32, end: i32, low: usize, high: Option<usize> }
impl Iterator for It {
    type Item = D;
    fn next(&mut self) -> Option<D> { self.at += 1; print!("{}n ", self.name); if self.at == self.end + 1 || self.at > self.end + 3 { None } else { Some(D(self.at)) } }
    fn size_hint(&self) -> (usize, Option<usize>) { print!("{}h ", self.name); (self.low, self.high) }
}
impl Drop for It { fn drop(&mut self) { print!("~{} ", self.name) } }
fn it(name: char, end: i32, low: usize) -> It { It { name, at: 0, end, low, high: None } }
/// One that knows its length and goes both ways.
struct Both(It);
impl Iterator for Both {
    type Item = D;
    fn next(&mut self) -> Option<D> { if self.0.at < self.0.end { self.0.next() } else { print!("{}e ", self.0.name); None } }
    fn size_hint(&self) -> (usize, Option<usize>) { let n = (self.0.end - self.0.at) as usize; print!("{}h{n} ", self.0.name); (n, Some(n)) }
}
impl DoubleEndedIterator for Both {
    fn next_back(&mut self) -> Option<D> { print!("{}b ", self.0.name); if self.0.at >= self.0.end { None } else { self.0.end -= 1; Some(D(self.0.end + 1)) } }
}
impl ExactSizeIterator for Both {}
fn both(name: char, end: i32) -> Both { Both(it(name, end, 0)) }
fn ds(n: i32) -> Vec<D> { (1..=n).map(D).collect() }
fn seen(x: &Option<D>) { match x { Some(x) => print!("[{}] ", x.0), None => print!("[] ") } }

/// All that takes the items of an iterator.
fn ways<I: Iterator<Item = D>>(name: &str, make: impl Fn() -> I) {
    let part = |what: &str| print!("\n{name} {what}: ");
    part("collect"); let v: Vec<D> = make().collect(); print!("| {} ", v.len()); drop(v);
    for room in [0, 2, 30] {
        part("extend"); let mut v = Vec::with_capacity(room); v.push(D(50)); v.extend(make()); print!("| {} ", v.len());
    }
    part("deque"); let v: VecDeque<D> = make().collect(); print!("| {} ", v.len()); drop(v);
    part("deque extend"); let mut v = VecDeque::with_capacity(4); v.push_front(D(50)); v.extend(make()); print!("| {} ", v.len()); drop(v);
    part("hint"); print!("{:?} ", make().size_hint());
    part("count"); print!("{} ", make().count());
    part("last"); seen(&make().last());
    part("nth"); let mut i = make(); seen(&i.nth(1)); seen(&i.next()); print!("{:?} ", i.size_hint()); drop(i);
    part("each"); make().for_each(|x| print!("[{}] ", x.0));
    part("fold"); print!("{} ", make().fold(0, |n, x| n * 3 + x.0));
    part("for"); for x in make() { if x.0 == 3 { break } print!("[{}] ", x.0) }
    part("unzip"); let (v, w): (Vec<D>, Vec<i32>) = make().map(|x| { let n = x.0; (x, n) }).unzip(); print!("| {} {w:?} ", v.len());
}
fn back<I: DoubleEndedIterator<Item = D>>(name: &str, make: impl Fn() -> I) {
    print!("\n{name} back: "); let mut i = make(); seen(&i.next_back()); seen(&i.next()); while let Some(x) = i.next_back() { print!("[{}] ", x.0) }
    drop(i);
    print!("\n{name} rev: "); let v: Vec<D> = make().rev().collect(); print!("| {} ", v.len());
}
fn main() {
    for (end, low) in [(0, 0), (3, 0), (6, 2), (9, 9)] {
        println!("\n{end} {low}");
        let a = || it('a', end, low);
        ways("plain", a);
        ways("map", || a().map(|x| D(x.0 * 2)));
        ways("filter", || a().filter(|x| x.0 % 2 == 1));
        ways("filter_map", || a().filter_map(|x| if x.0 % 3 == 0 { None } else { Some(x) }));
        ways("chain", || a().chain(it('b', 2, 1)));
        ways("zip", || a().zip(it('b', 4, 1)).map(|(x, y)| { print!("p{} ", y.0); x }));
        ways("zip range", || (0..4).zip(a()).map(|(_, x)| x));
        ways("take", || a().take(4));
        ways("skip", || a().skip(2));
        ways("step_by", || a().step_by(2));
        ways("take_while", || a().take_while(|x| x.0 < 3));
        ways("skip_while", || a().skip_while(|x| x.0 < 3));
        ways("peekable", || { let mut p = a().peekable(); print!("{} ", p.peek().is_some()); p });
        ways("fuse", || a().fuse());
        ways("inspect", || a().inspect(|x| print!("i{} ", x.0)));
        ways("flat_map", || a().flat_map(|x| it('c', x.0 % 3, 1)));
        ways("flatten array", || a().map(|x| [D(x.0 + 10), x]).flatten());
        ways("flatten option", || a().map(|x| if x.0 % 3 == 0 { None } else { Some(x) }).flatten());
        let b = || both('b', end);
        ways("both", b);
        back("both", b);
        back("take back", || b().take(3));
        back("skip back", || b().skip(1));
        back("zip back", || b().zip(both('c', 4)).map(|(x, _)| x));
        back("chain back", || b().chain(both('c', 2)));
        back("enumerate back", || b().enumerate().map(|(i, x)| D(x.0 + i as i32 * 10)));
        ways("list", || ds(end).into_iter());
        ways("list map", || ds(end).into_iter().map(|x| D(x.0 + 1)));
        ways("cloned", || { let v = ds(end); let w: Vec<D> = v.iter().cloned().collect(); w.into_iter() });
        ways("range zip", || (0..end).map(|i| { print!("m{i} "); i }).zip(0..3).map(|(x, _)| D(x)));
    }
    // Room that is there already, and how much a list takes.
    let mut v = Vec::new(); v.reserve_exact(2);
    for i in 0..3 { v.push(D(i)) }
    v.reserve_exact(3); v.extend(it('r', 9, 0));
    let all = [vec![D(1)], vec![D(2), D(3)]].concat();
    println!("\n{} {}", v.len(), all.len());
    let a = [Some(1), None, Some(3)];
    let mut i = a.iter().flatten();
    println!("{:?} {:?} {:?} {:?}", i.size_hint(), i.next(), i.next_back(), i.size_hint());
    for x in a.iter().enumerate().map(|(i, x)| x.unwrap_or(9) + i as i32) { print!("{x} ") }
    for (i, x) in a.iter().enumerate().skip(1).filter(|p| p.1.is_some()) { println!("{i} {x:?}") }
}
