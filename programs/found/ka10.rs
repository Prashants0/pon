// Both debug and release: rustc succeeds, Tovi panics at types.rs:145 checking the unused impl.
trait A { type T; const X: Self::T; }
impl<U: A> A for Option<U> { type T = U::T; const X: Self::T = U::X; }
fn main() {}
