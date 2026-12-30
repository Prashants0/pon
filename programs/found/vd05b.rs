use std::{collections::{BinaryHeap, binary_heap::PeekMut}, cell::RefCell, mem::ManuallyDrop, rc::Rc};
fn ch(x: &mut i32) { *x -= 10 }
fn s(x: &str) -> usize { x.len() }
fn main() {
    let mut h = BinaryHeap::from(vec![5, 9, 7]);
    { let mut p = h.peek_mut().unwrap(); ch(&mut p); }
    println!("{:?}", h.into_sorted_vec());
    let mut h = BinaryHeap::from(vec![5, 9, 7]);
    { let mut p = h.peek_mut().unwrap(); ch(&mut p); println!("{}", PeekMut::pop(p)); }
    println!("{:?}", h.into_sorted_vec());
    let r = RefCell::new(3); { let mut g = r.borrow_mut(); let x: &mut i32 = &mut g; *x += 1; ch(x); ch(&mut g); } println!("{r:?}");
    let t = Rc::new(String::from("abc")); println!("{}", s(&t));
    let mut v = vec![ManuallyDrop::new(1), ManuallyDrop::new(2)]; for x in &mut v { ch(x) } for x in v.iter_mut() { ch(x) } println!("{v:?}");
    let mut arr = [ManuallyDrop::new(1); 2]; for i in 0..2 { ch(&mut arr[i]) } println!("{arr:?}");
    let mut m = ManuallyDrop::new([1, 2, 3]); { let q: &mut [i32] = &mut *m; q[0] = 9; } m[1] = 8; m.swap(0, 2); println!("{m:?}");
    let mut p = Some(ManuallyDrop::new(4)); if let Some(x) = &mut p { ch(x) } println!("{p:?}");
    struct S { m: ManuallyDrop<Vec<i32>> } impl S { fn f(&mut self) { g(&mut self.m); g(&mut self.m) } } fn g(v: &mut Vec<i32>) { v.push(1) }
    impl Drop for S { fn drop(&mut self) { self.f(); println!("{:?}", self.m); unsafe { ManuallyDrop::drop(&mut self.m) } } }
    let mut z = S { m: ManuallyDrop::new(vec![]) }; z.f(); g(&mut z.m); println!("{:?}", z.m);
}
