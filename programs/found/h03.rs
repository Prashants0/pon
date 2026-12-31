// a/b: a method of a trait `V<'a>` that takes `&'a self` and gives an associated type.
// rustc 1.100.1: refuses: error[E0597]: `a` does not live long enough
// Tovi: prints `5`
// Place: as h01.
trait V<'a> { type I; fn it(&'a self) -> Self::I; }
struct A(Vec<i32>);
impl<'a> V<'a> for A { type I = &'a i32; fn it(&'a self) -> &'a i32 { &self.0[0] } }
fn main() { let r; { let a = A(vec![5]); r = a.it(); } println!("{r}"); }
