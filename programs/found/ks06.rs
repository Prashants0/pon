// rustc (debug & -O): compile error (index out of bounds: len is 2 but index is 5); Tovi (debug & --release): accepts.
const A: [i32; 2] = [10, 20];
fn f() -> &'static i32 { &A[5] }
fn main() {}
