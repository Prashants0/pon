// Internal error "`main` failed without an error" (older: also in 1c0cef3a) where rustc says E0277: a declared type whose bound the argument does not meet, with an associated type in a field. From hunt 52472128880.
trait I { type O; }
struct S<T>(T);
struct H<X: I> { s: S<X::O> }
fn main() { let h: H<i64> = H { s: S(1) }; }
