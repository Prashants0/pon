// Wrong refuse of valid Rust: rustc accepts and prints `ok`, Tovi rejects `wrong-signature` (`f must say here what lasts longer than something else just as it does in the trait`).
// Cause: `block.rs:380` (`if more(g, a) != more(h, b)`) forbids an impl method from omitting an unnecessary `where` bound from the trait or explicitly stating a bound already implied by the trait/impl header (`Tr<'a, T: 'a>`, `Tr<T: 'static>`, `impl<'a, 'b> Tr<'a, 'b> where 'a: 'b`).
// Repro: `tovi check --no-daemon kn05.rs` vs `rustc --edition 2024 kn05.rs`.
trait Tr { fn f<T: 'static>(&self, t: T); }
struct S;
impl Tr for S { fn f<T>(&self, _t: T) {} }
fn main() { S.f(1); println!("ok"); }
