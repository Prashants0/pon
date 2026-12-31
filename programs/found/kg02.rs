// Both debug and release: rustc rejects E0276 (impl has `where T: 'static` for trait `where T: 'a`), Tovi accepts; tovi55 does it too.
trait Tr { fn f<'a, T>(&self, x: &'a str, t: T) where 'a: 'a, T: 'a; }
struct S;
fn ever<T: 'static>(_: T) {}
impl Tr for S { fn f<'a, T>(&self, _x: &'a str, t: T) where 'a: 'a, T: 'static { ever(t); } }
fn call<'a, T: 'a, U: Tr>(u: &U, x: &'a str, t: T) { u.f(x, t); }
fn main() { let s = String::from("hi"); call(&S, &s, s.as_str()); }
