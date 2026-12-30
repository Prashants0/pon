#![allow(unreachable_code)]
fn a(v: &mut Vec<i32>) { return; [1, 2].iter().for_each(|x| v.push(*x)); }
fn b(v: &mut Vec<i32>) { if true { return } [1, 2].iter().for_each(|x| v.push(*x)); }
struct W { v: Vec<i32> }
impl W { fn c(&mut self) { if true { return self.v.clear() } [1, 2].iter().for_each(|x| self.v.push(*x)); }
 fn d(&mut self) { return self.v.clear(); let mut k = 0; [1, 2].iter().for_each(|x| { k += 1; self.v.push(*x + k) }); } }
fn main() { g(); let mut v = vec![7]; a(&mut v); b(&mut v); let mut w = W { v }; w.c(); w.d(); println!("{:?}", w.v); }
struct Q<T> { v: Vec<T>, n: usize }
impl<T: Copy> Q<T> { fn e(&mut self, x: T) { if size_of::<T>() == 4 { return self.v.clear() } [x, x].iter().for_each(|x| { self.n += 1; self.v.push(*x) }); } }
#[allow(dead_code)] fn g() { let mut q = Q { v: vec![1i32], n: 0 }; q.e(5); let mut q = Q { v: vec![1i64], n: 0 }; q.e(5); println!("{}", q.n) }
