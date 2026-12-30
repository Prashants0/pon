use std::mem::{self, align_of, align_of_val, size_of, size_of_val};
struct A(u8, u32); struct T<X>(X, u8); const N: usize = size_of::<A>(); static B: [u8; size_of::<(u8, u16)>()] = [1; size_of::<(u8, u16)>()];
const _: () = assert!(size_of::<Option<Box<i32>>>() == 8); const fn words<X>() -> usize { size_of::<X>().div_ceil(8) }
trait S { const SIZE: usize; } impl<X> S for X { const SIZE: usize = mem::size_of::<X>(); }
mod own { pub fn size_of<T>() -> usize { 77 } pub fn f() -> usize { size_of::<u8>() } }
fn g<X: ?Sized>(x: &X) -> (usize, usize) { (size_of_val(x), align_of_val(x)) } fn h<X>() -> [usize; 2] { [size_of::<X>(), align_of::<X>()] }
fn main() {
    println!("{N} {:?} {} {} {}", B, words::<[u8; 17]>(), <A as S>::SIZE, <T<u64>>::SIZE); println!("{} {}", own::size_of::<u8>(), own::f());
    println!("{:?} {:?} {:?} {:?}", g("abc"), g(&[1u16, 2, 3][..]), g(&A(1, 2)), g(&[0u64; 0]));     println!("{:?} {:?} {:?} {:?}", h::<T<u16>>(), h::<&str>(), h::<Option<char>>(), h::<Option<Option<bool>>>()); println!("{} {}", size_of_val(&5), size_of_val(&(1u8, 2.0f32))); let v = vec![1u32; 9]; println!("{} {} {}", size_of_val(&v), size_of_val(&v[..]), size_of_val(&*v)); println!("{}", mem::size_of::<fn()>()); println!("{}", mem::align_of::<u128>()); let bits = 8 * size_of::<u32>() as u32; println!("{}", 1u32 << (bits - 1)); let mut a = [0u8; size_of::<u64>()]; a[size_of::<u64>() - 1] = 1; println!("{a:?}");
    println!("{}", size_of_val("é")); println!("{:?}", [size_of::<String>(), size_of::<std::collections::HashMap<u8, u8>>(), size_of::<std::rc::Rc<str>>()]);
}
