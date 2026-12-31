// rustc: accepted (prints 2). Tovi refuses with `error[not-a-value]: in the length: in the length: B is a type here`:
// because `written.rs:355` requires `open.is_empty()` for `<` to compare, `1 < B` inside `::<{ ... }>` is treated as generic `<`,
// making `ahead == T::Lt` look up `B` in Space::Type first (also notice `m::G::<i32, B>::N` fails the opposite way at `written.rs:367` because `ahead == T::Comma` leaves `typed = false`).
mod m {
    pub struct G<const K: usize>;
    impl<const K: usize> G<K> {
        pub const N: usize = K;
    }
}
mod a { pub const B: usize = 5; }
mod b { pub type B = usize; }
use a::B;
use b::B;
fn f() -> [i32; m::G::<{ if 1 < B { 2 } else { 1 } }>::N] { [1, 2] }
fn main() { println!("{}", f().len()) }
