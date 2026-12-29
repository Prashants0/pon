// rustc --edition=2024 (debug and -O): exits 0, prints "S(5, PhantomData<i32>)".
// Pon: compile error[bad-derive]: `Debug` cannot be derived here, because `PhantomData<T>` does not have it.
// crates/pon_front/src/extras.pon:29 omits `impl<T> Debug for PhantomData<T>`.
use std::marker::PhantomData;
#[derive(Debug)]
struct S<T>(i32, PhantomData<T>);
fn main() { println!("{:?}", S::<i32>(5, PhantomData)); }
