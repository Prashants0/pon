// CRASH OF THE COMPILER ON A WRONG PROGRAM (low, older than 814f72ff).
// rustc: E0283, type annotations needed. Tovi: internal compiler error: `main` failed without an error.
// The same in `const K: i32 = <A as Z<_>>::N;`.
// Repair: like other types that stay open: "cannot tell the types here".
trait Z<T> { const N: i32; }
struct A;
impl Z<u8> for A { const N: i32 = 8; }
impl Z<i8> for A { const N: i32 = 9; }
fn main() { let v = <A as Z<_>>::N; println!("{}", v); }
