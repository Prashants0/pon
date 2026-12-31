// rustc --edition=2024 (debug and -O): exits 0, prints "S(5, PhantomData<i32>)".
// Tovi: compile error[bad-derive]: `Debug` cannot be derived here, because `PhantomData<T>` does not have it.
// crates/tovi_front/src/extras.tovi:29 omits `impl<T> Debug for PhantomData<T>`.
use std::marker::PhantomData;
#[derive(Debug)]
struct S<T>(i32, PhantomData<T>);
fn main() { println!("{:?}", S::<i32>(5, PhantomData)); }
