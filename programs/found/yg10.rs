#[derive(Debug, Clone)]
enum E<'a> { B(&'a i32), O(i32), S(String), T(String, String) }
trait Own { type O; fn own(&self) -> Self::O; }
impl Own for i32 { type O = i32; fn own(&self) -> i32 { *self } }
enum C<'a, B: Own> { B(&'a B), O(B::O) }
fn g<'b, 'a, B: Own>(x: &'b mut C<'a, B>) -> &'b mut B::O {
    match x { C::B(b) => { *x = C::O(b.own()); match x { C::O(o) => o, _ => unreachable!() } } C::O(o) => o }
}
fn f(x: &mut E<'_>) { match x { E::B(b) => { *x = E::O(b.clone()) } E::S(s) => { *x = E::T(s.clone(), s.clone() + "2") } E::T(a, b) => { *x = E::S(a.clone() + b) } _ => {} } }
fn h(mut x: E<'_>) -> E<'_> { match &mut x { E::B(b) => { x = E::O(**b + 1) } E::S(s) => { let k = s.len(); x = E::T(s.clone(), k.to_string()) } _ => {} } x }
fn main() {
    let n = 5; let mut e = E::B(&n); f(&mut e); println!("{:?}", e);
    let mut s = E::S("ab".into()); f(&mut s); println!("{:?}", s); f(&mut s); println!("{:?}", s);
    println!("{:?} {:?}", h(E::B(&n)), h(E::S("q".into())));
    let mut c = C::B(&41); *g(&mut c) += 1; println!("{}", g(&mut c));
}
