// WRONG VALUE and USE AFTER FREE, debug and --release, pon-threads2 02672141, no undefined behaviour. `&mut m` of a ManuallyDrop, given where a `&mut T` is wanted,
// changes another copy than the one that is used afterwards as a whole ({:?}, a move, into_inner; a guard's Drop too). rustc: "ManuallyDrop { value: 2 }",
// "[1, 2, 3]"; Pon: "ManuallyDrop { value: 1 }" and "[1]" out of freed memory (the memory guard: realloc of a freed block). Right: `*m += 1`, `ch(&mut *m)`, m.push(..).
use std::mem::ManuallyDrop;
fn ch(x: &mut i32) { *x += 1 }
fn push(x: &mut Vec<i32>, n: i32) { x.push(n) }
fn main() {
    let mut m = ManuallyDrop::new(1); ch(&mut m); println!("{m:?}");
    let mut v = ManuallyDrop::new(vec![1]); push(&mut v, 2); push(&mut v, 3); println!("{:?}", ManuallyDrop::into_inner(v));
}
