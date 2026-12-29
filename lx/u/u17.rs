use std::convert::Infallible;
type R<T> = Result<T, Infallible>; fn f() -> R<i32> { let Ok(a) = g(); let b = g()?; Ok(a + b) } fn g() -> R<i32> { Ok(4) } fn main() { let Ok(x) = f(); println!("{x}"); if let Ok(y) = f() { println!("{y}"); } let Ok(z) = f() else { unreachable!() }; println!("{z}"); }
