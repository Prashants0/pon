// What a macro was given stays one thing in `thread_local!`: values, types, paths with `$crate`, and `$v:vis`.
use std::cell::{Cell, RefCell};
use std::fmt::Debug;
fn twice(x: i32) -> i32 { x * 2 }
macro_rules! keys { ($($n:ident $m:ident $e:expr),*) => { thread_local! { $(static $n: Cell<i32> = Cell::new($e * 2); static $m: Cell<i32> = Cell::new(-$e);)* } } }
macro_rules! flag { ($n:ident, $e:expr) => { thread_local! { static $n: Cell<bool> = Cell::new(!$e); } } }
macro_rules! half { ($n:ident, $e:expr) => { thread_local! { static $n: Cell<i32> = const { Cell::new($e / 2) }; } } }
macro_rules! one { ($n:ident, $e:expr) => { std::thread_local!(static $n: Cell<i32> = Cell::new(2 * $e)); } }
macro_rules! block { ($n:ident, $b:block) => { thread_local! { static $n: Cell<i32> = const $b } } }
macro_rules! whole { ($(#[$a:meta])* $v:vis $n:ident : $t:ty = $e:expr) => { thread_local! { $(#[$a])* $v static $n: $t = $e; } } }
macro_rules! behind { ($n:ident, $t:ty, $e:expr) => { thread_local! { pub(crate) static $n: Box<$t> = Box::new($e); } } }
macro_rules! root { ($n:ident, $e:expr) => { thread_local! { static $n: Cell<i32> = Cell::new($crate::twice($e) + $crate::twice(1)); } } }
macro_rules! list { ($n:ident, $t:ty, $($e:expr),*) => { thread_local! { static $n: RefCell<Vec<$t>> = RefCell::new(vec![$($e * 3),*]); } } }
macro_rules! deep { ($n:ident, $e:expr) => { half!($n, $e * 4); } }
keys!(A AN 1 + 2, C CN 1 - 2);
flag!(B, 1 == 2);
half!(D, 4 + 4);
one!(E, 1 + 2);
block!(F, { let x = 3; Cell::new(x - 1) });
mod inner {
    use super::*;
    whole!(#[cfg(all())] pub(crate) G: Cell<i32> = Cell::new(7));
    whole!(pub H: Cell<Option<i32>> = Cell::new(Some(8)));
    whole!(I: Cell<u8> = Cell::new(9));
    whole!(#[cfg(any())] I: Cell<u8> = Cell::new(10));
    pub fn i() -> u8 { I.replace(1) + I.get() }
}
behind!(J, dyn Fn(i32) -> i32, |x| x - 1);
behind!(K, dyn Iterator<Item = i32>, 1..3);
behind!(L, dyn Debug + Send, "l");
root!(M, 3 - 1);
list!(N, i64, 1 + 1, 2 - 3);
deep!(O, 1 + 2);
thread_local! { static P: RefCell<Box<dyn Iterator<Item = i32>>> = RefCell::new(Box::new((1..4).map(|x| x << 1))); }
fn main() {
    println!("{} {} {} {} {} {} {} {}", A.get(), AN.get(), C.get(), CN.get(), B.get(), D.get(), E.get(), F.get());
    println!("{} {:?} {}", inner::G.get(), inner::H.take(), inner::i());
    println!("{} {} {:?}", J.with(|f| f(5) * 2), K.with(|k| k.size_hint().0), L.with(|l| format!("{l:?}")));
    println!("{} {:?} {} {}", M.get(), N.take(), O.get(), P.with_borrow_mut(|p| p.sum::<i32>()));
    println!("{}", std::thread::spawn(|| A.replace(4) + A.get() + inner::i() as i32).join().unwrap());
}
