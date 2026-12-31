// Both debug and release: rustc prints 9, Tovi prints 4 by reading Self::K instead of Self::T::K.
trait A { const K: i32; }
trait B { type T: A; const K: i32 = 4; const N: i32 = Self::T::K; }
impl A for u8 { const K: i32 = 9; }
impl B for i8 { type T = u8; }
fn main() { println!("{}", i8::N); }
