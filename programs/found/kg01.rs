// Both debug and release: rustc rejects E0623 (impl has `where 'b: 'a` for trait `where 'a: 'b`), Tovi accepts and reads a dangling &str at runtime; tovi55 does it too.
trait Tr { fn put<'a, 'b>(&self, dst: &mut &'a str, src: &'b str) where 'a: 'b; }
struct S;
impl Tr for S { fn put<'a, 'b>(&self, dst: &mut &'a str, src: &'b str) where 'b: 'a { *dst = src; } }
fn call<'a, 'b, T: Tr>(t: &T, dst: &mut &'a str, src: &'b str) where 'a: 'b { t.put(dst, src); }
fn main() {
    let mut r = "hi";
    { let s = String::from("boom"); call(&S, &mut r, &s); }
    println!("{}", r);
}
