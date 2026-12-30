// Lists of values without bytes have room for any number of them, with a `drop` too.
use std::collections::BinaryHeap;
struct Z;
impl Drop for Z { fn drop(&mut self) { print!("d"); } }
struct Two(Z, (), [Z; 2]);
enum One { Only(Z) }
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Q;
impl Drop for Q { fn drop(&mut self) { print!("q"); } }
struct Asks(usize);
impl Iterator for Asks { type Item = Z; fn next(&mut self) -> Option<Z> { if self.0 == 0 { return None } self.0 -= 1; Some(Z) } fn size_hint(&self) -> (usize, Option<usize>) { print!("h"); (self.0 * 3, None) } }
struct Lies(usize);
impl Iterator for Lies { type Item = (); fn next(&mut self) -> Option<()> { if self.0 == 0 { return None } self.0 -= 1; Some(()) } fn size_hint(&self) -> (usize, Option<usize>) { print!("h"); (usize::MAX, None) } }
fn main() {
    let mut v: Vec<Z> = Vec::with_capacity(usize::MAX);
    v.push(Z); v.push(Z); println!("{}", v.len());
    v.extend(Asks(9)); println!(" {}", v.len());
    v.reserve(1 << 60); v.reserve_exact(1 << 61); v.truncate(3); println!(" {}", v.len());
    let w: Vec<Z> = Asks(6).collect(); println!(" {}", w.len());
    let l: Vec<()> = Lies(6).collect(); println!(" {}", l.len());
    let mut l: Vec<()> = Vec::new(); l.extend(Lies(7)); println!(" {}", l.len());
    let mut t: Vec<Two> = Vec::with_capacity(1 << 62); t.push(Two(Z, (), [Z, Z])); println!("{}", t.len());
    let mut o: Vec<One> = Vec::with_capacity(1 << 63); o.push(One::Only(Z)); println!("{}", o.len());
    let mut a: Vec<[Z; 3]> = Vec::with_capacity(1 << 63); a.push([Z, Z, Z]); println!("{}", a.len());
    let mut u: Vec<(Z, Z)> = Vec::new(); u.reserve(usize::MAX); u.push((Z, Z)); println!("{}", u.len());
    let mut e: Vec<[u64; 0]> = Vec::with_capacity(usize::MAX); e.push([]); println!("{}", e.len());
    let mut h: BinaryHeap<Q> = BinaryHeap::with_capacity(usize::MAX); h.push(Q); h.reserve(usize::MAX - 1); println!("{}", h.len());
    drop(v); println!(); drop(w); println!(); drop(t); println!(); drop(o); println!(); drop(a); println!(); drop(u); println!(); drop(h); println!();
    large::<1>(); large::<2>(); large::<1024>(); large::<1025>();
}
/// Room for the first one is made for more of them if they are small. How often the iterator is asked shows it.
struct Few(usize);
impl Iterator for Few { type Item = u8; fn next(&mut self) -> Option<u8> { if self.0 == 0 { return None } self.0 -= 1; Some(1) } fn size_hint(&self) -> (usize, Option<usize>) { print!("h"); (0, None) } }
fn large<const N: usize>() {
    for n in 0..10 {
        let mut v: Vec<[u8; N]> = Few(n).map(|x| [x; N]).collect(); print!(" {}", v.len());
        v.extend(Few(9).map(|x| [x; N])); println!(" {}", v.len());
        let mut v: Vec<[u8; N]> = Vec::new(); for _ in 0..n { v.push([2; N]) }
        v.extend(Few(9).map(|x| [x; N])); print!(" {}", v.len());
        let mut v: Vec<[u8; N]> = Vec::new(); v.resize(n, [3; N]); v.extend(Few(9).map(|x| [x; N])); println!(" {}", v.len());
    }
}
