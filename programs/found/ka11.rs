// Both debug and release: rustc prints 1, Tovi reports recursive-constant.
trait A { const N: i32; }
trait B { type T: A; const N: i32 = Self::T::N; }
impl A for u8 { const N: i32 = 1; }
impl B for i8 { type T = u8; }
fn main() { println!("{}", i8::N); }
