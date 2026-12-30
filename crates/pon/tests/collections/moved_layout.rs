//! A type with a `drop` of its own is laid as in Rust, and is dropped however it was made.
use std::mem::{self, MaybeUninit};
#[repr(C)] struct C { a: i32, b: i32 } impl Drop for C { fn drop(&mut self) { println!("drop {} {}", self.a, self.b) } }
#[repr(transparent)] struct T(i32); impl Drop for T { fn drop(&mut self) { println!("drop {}", self.0) } }
struct S { a: i32, b: i32 } impl Drop for S { fn drop(&mut self) { println!("drop {} {}", self.a, self.b) } }
fn main() {
    let c = C { a: 1, b: 2 }; let p = &raw const c as *const i32; println!("{} {}", unsafe { *p }, unsafe { *p.add(1) });
    let v = vec![T(4), T(5)]; println!("{:?}", unsafe { std::slice::from_raw_parts(v.as_ptr() as *const i32, 2) });
    { let _z: S = unsafe { mem::zeroed() }; }
    let mut u = MaybeUninit::<S>::uninit(); let p = u.as_mut_ptr();
    unsafe { (&raw mut (*p).a).write(5); (&raw mut (*p).b).write(6); drop(u.assume_init()) }
}
