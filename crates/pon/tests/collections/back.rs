// How often iterators that are read from the back ask the one below them for something, and what they let go of when.
use std::fmt::Debug;
struct D(i32);
impl Drop for D { fn drop(&mut self) { print!("~{} ", self.0); } }
impl Debug for D { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "D{}", self.0) } }
struct A(i32, i32, char);
impl Iterator for A {
    type Item = D;
    fn next(&mut self) -> Option<D> { print!("n"); if self.1 == self.0 { return None } self.1 += 1; Some(D(self.1 - 1)) }
    fn size_hint(&self) -> (usize, Option<usize>) { print!("h"); let n = (self.0 - self.1) as usize; (n, Some(n)) }
}
impl ExactSizeIterator for A {}
impl DoubleEndedIterator for A { fn next_back(&mut self) -> Option<D> { print!("b"); if self.0 == self.1 { return None } self.0 -= 1; Some(D(self.0)) } }
impl Drop for A { fn drop(&mut self) { print!("~{} ", self.2); } }

fn then<I: DoubleEndedIterator>(mut it: I, name: &str) where I::Item: Debug { println!(" then {:?} {name}", it.next_back()); }
fn back<I: DoubleEndedIterator>(name: &str, make: impl Fn() -> I) where I::Item: Debug {
    for n in [0, 1, 5] {
        let mut it = make(); print!("{:?} {:?}", it.nth_back(n), it.nth_back(1)); then(it, name);
        let mut it = make().rev(); print!("{:?} {:?} {:?}", it.nth(n), it.next(), it.nth_back(0)); then(it, name);
        let mut k = 0; let mut it = make(); print!("{:?}", it.rfind(|_| { k += 1; k > n })); then(it, name);
        let mut it = make(); print!("{:?}", it.try_rfold(n, |a, x| { print!("[{x:?}]"); if a == 0 { None } else { Some(a - 1) } })); then(it, name);
        let mut k = 0; let mut it = make().rev(); print!("{:?}", it.find_map(|x| { k += 1; if k > n { Some(x) } else { None } })); then(it, name);
        let mut k = 0; let mut it = make().rev().map(|x| { k += 1; k > n || { drop(x); false } }); print!("{}", it.any(|x| x)); then(it, name);
        let mut k = 0; let mut it = make().filter(|_| { k += 1; k > n }); print!("{:?}", it.next_back()); then(it, name);
    }
    println!("{}", make().rfold(0, |a, x| { print!("[{x:?}]"); a + 1 }));
    make().rev().for_each(|x| print!("[{x:?}]"));
    for x in make().rev() { print!("[{x:?}]") }
    println!("{} {:?}", make().rev().count(), make().rev().last());
    for x in make().rev().step_by(2) { print!("[{x:?}]") }
    for x in make().rev().skip(1).filter_map(|x| Some(x)) { print!("[{x:?}]") }
    println!("{}", make().rev().inspect(|_| print!("i")).rfold(0, |a, _| a + 1));
}
fn known<I: DoubleEndedIterator + ExactSizeIterator>(name: &str, make: impl Fn() -> I) where I::Item: Debug {
    back(name, || make());
    for n in [0, 1, 2, 9] {
        let mut k = 0; let mut it = make(); print!("{:?}", it.rposition(|_| { k += 1; k > n })); then(it, name);
        back(name, || make().take(n));
        back(name, || make().skip(n).step_by(n + 1));
    }
    back(name, || make().enumerate());
    back(name, || { let mut it = make().peekable(); it.peek(); it });
    back(name, || { let mut it = make().step_by(2); it.next(); it });
}
fn main() {
    for n in [0, 1, 3, 4] {
        known("plain", || A(n, 0, 'a'));
        known("enumerate", || A(n, 0, 'a').enumerate().map(|(i, x)| (x, i)));
        known("fuse", || A(n, 0, 'a').fuse());
        back("chain", || A(n, 0, 'a').chain(A(2, 0, 'b')));
        back("zip", || A(n, 0, 'a').zip(A(2, 0, 'b')));
        back("flat", || A(n, 0, 'a').flat_map(|x| A(x.0, 0, 'i')));
        back("flatten", || A(n, 0, 'a').map(|x| A(x.0, 0, 'i')).flatten());
        back("begun", || { let mut it = A(n, 0, 'a').flat_map(|x| A(x.0 + 1, 0, 'i')); it.next(); it });
    }
    let v = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
    for n in [0, 1, 8, 9, 11, 12, 99] {
        println!("{:?} {:?} {:?} {:?}", v.iter().nth_back(n), v.into_iter().nth_back(n), v.to_vec().into_iter().nth_back(n), v.iter().copied().enumerate().nth_back(n));
        println!("{:?} {:?} {:?}", v.iter().enumerate().nth(n), v.iter().copied().rev().nth(n), v.iter().step_by(3).nth_back(n));
        println!("{:?}", vec![D(1), D(2), D(3), D(4)].into_iter().nth_back(n));
        println!("{:?}", [D(1), D(2), D(3), D(4)].into_iter().nth_back(n));
    }
}
