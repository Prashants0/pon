// Tovi: stack overflow of the compiler; rustc: E0391. An alias that names itself, behind two types with a derived `Clone`.
type L = Vec<L>;
#[derive(Clone)] struct B(L);
#[derive(Clone)] struct A(Vec<B>);
fn f(x: A) { let _ = x.clone(); }
fn main() {}
