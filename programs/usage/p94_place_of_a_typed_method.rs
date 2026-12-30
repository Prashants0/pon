mod m { pub struct W<T>(pub T); impl<T> W<T> { pub fn cut<const N: usize>(self, v: &[u8]) -> usize { v.as_chunks::<N>().0.len() } } }
macro_rules! k { ($e:expr, $n:literal) => { $e.as_chunks::<$n>() } } macro_rules! j { ($($t:tt)*) => { $($t)* } }
fn main() { let a = [1u8; 9]; println!("{}", m::W(1).cut::<2>(&a)); println!("{:?}", k!(a, 4)); println!("{:?}", j!(a.as_chunks::<5>())); let s = m::W("a"); j! { println!("{}", s.cut::<0>(&a)); } }
