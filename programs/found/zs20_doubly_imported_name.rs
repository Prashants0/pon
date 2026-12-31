pub trait Q { fn q(&self, n: i32) -> i32 { if n <= 0 { return 5; } 0i32.wrapping_add({ use H::*; let x = V { n, k: 1 }; match x { V { n, k } => n.wrapping_sub(k), P(k) => k, Z => 3 } }).wrapping_add({ use H::{V, P, Z}; fn T(n: i32) -> i32 { n } let x = P(n); match x { V { n, k } => n.wrapping_sub(k), P(k) => k, Z => 8 } }).wrapping_add(b::S(5).0) } }
pub const N: usize = (crate::a::K % 50 + 0) as usize % 7 + 1;
pub(in crate) const T: i32 = N as i32 + 3;
#[derive(Clone, Copy)] pub enum H { V { n: i32, k: i32 }, P(i32), Z }
impl crate::a::c::T { const L: usize = 1; }
pub(in crate) const K: i32 = 9;
pub const P: i32 = 3;
impl self::Q for crate::a::c::T {  }
use crate::a::c::*;
type A = [i32; self::N];
pub mod a {
    const T: i32 = crate::P % 50 + 6;
    pub trait P { fn q(&self, n: i32) -> i32 { if n <= 0 { return 3; } 0i32.wrapping_add({ use super::H::{self}; fn a(n: i32) -> i32 { n } if let H::V { k, .. } = (H::Z) { k } else { n } }).wrapping_add({ use super::*; fn f(n: i32) -> i32 { n + 6 } f(n - 1) }) } }
    pub(in crate) fn Q<X>(_: X, n: i32) -> i32 { if n <= 0 { return 3; } 0i32.wrapping_add({ use super::*; fn h(n: i32) -> i32 { n + 6 } h(n - 1) }) }
    pub const K: i32 = 5;
    impl crate::a::c::T { pub fn q(&self, n: i32) -> i32 { if n <= 0 { return 3; } 0i32.wrapping_add(1).wrapping_add({ use crate::b::T::*; fn g(n: i32) -> i32 { n } if let V { k, .. } = (V { n, k: 5 }) { k } else { n } }).wrapping_add({ use crate::H::{V, P, Z}; let x = Z; match x { V { n, k } => n.wrapping_sub(k), P(k) => k, Z => 4 } }) } }
    use crate::a::c::*;
    pub mod c {
        pub type K = crate::b::S;
        #[derive(Clone, Copy)] pub struct T(i32);
        impl crate::a::P for [i32; super::super::N] {  }
        pub(crate) fn a(n: i32) -> i32 { if n <= 0 { return 4; } 0i32.wrapping_add(T(n).q(n - 1)).wrapping_add(self::a(n - 1)).wrapping_add(super::K % 50 + 7).wrapping_add({ use crate::H::{}; let x = crate::H::Z; match x { crate::H::V { n, k } => n.wrapping_sub(k), crate::H::P(k) => k, crate::H::Z => 7 } }) }
    }
    pub mod a {
    }
}
pub mod b {
    impl crate::a::P for S {  }
    pub const N: usize = crate::N % 5 + 2;
    fn f<X>(_: X, n: i32) -> i32 { if n <= 0 { return 0; } 0i32.wrapping_add(crate::a::c::a(n - 1)) }
    #[derive(Clone, Copy)] pub enum T { V { n: i32, k: i32 }, P(i32), Z }
    #[derive(Clone, Copy)] pub struct S(pub(in crate) i32);
    pub(crate) type K = S;
    pub type A = self::S;
    pub(in crate) use crate::b;
}
fn main() {
    let n = 3;
    println!("{}", 0i32.wrapping_add({ use self::H::{}; let x = self::H::Z; match x { self::H::V { n, k } => n.wrapping_sub(k), self::H::P(k) => k, self::H::Z => 0 } }).wrapping_add(a(n - 1)).wrapping_add({ use a::*; use self::a; use crate::a::c::*; a(n - 1) }));
}
#[test]
fn works() { let n = 1; assert_eq!(0i32.wrapping_add({ use self::H::{}; let x = self::H::Z; match x { self::H::V { n, k } => n.wrapping_sub(k), self::H::P(k) => k, self::H::Z => 0 } }).wrapping_add(a(n - 1)).wrapping_add({ use a::*; use self::a; use crate::a::c::*; a(n - 1) }), 7); }
