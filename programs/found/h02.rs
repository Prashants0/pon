// a/b: two live `&mut` to one Vec.
// rustc 1.100.1: refuses: error[E0499]: cannot borrow `v` as mutable more than once at a time
// Tovi: prints `[1, 1, 2]`
// Place: as h01, through a bound of a generic function.
trait S<'a> { fn g(self) -> &'a mut Vec<i32>; }
impl<'a> S<'a> for &'a mut Vec<i32> { fn g(self) -> &'a mut Vec<i32> { self } }
fn f<'a, T: S<'a>>(t: T) -> &'a mut Vec<i32> { t.g() }
fn main() { let mut v = vec![1]; let a = f(&mut v); let b = f(&mut v); a.push(1); b.push(2); println!("{v:?}"); }
