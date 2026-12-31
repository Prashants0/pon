// rustc: E0624, associated constant `N` is private. Tovi accepts and runs it (prints 2 in debug and --release):
// `<` inside `{ ... }` within `::<...>` is not treated as a comparison because `written.rs:355` checks `open.is_empty()`,
// pushing an extra `None` onto `open` so `>` pops `None` instead of `Some("m::G")` and skips the privacy check on `::N` (same for private `const fn n()`).
mod m {
    pub struct G<const K: usize>;
    impl<const K: usize> G<K> {
        const N: usize = K;
    }
}
fn f() -> [i32; m::G::<{ if 1 < 2 { 2 } else { 1 } }>::N] { [1, 2] }
fn main() { println!("{}", f().len()) }
