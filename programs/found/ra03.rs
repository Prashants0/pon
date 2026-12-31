// CRITICAL (use-after-free; also yields two &mut with &'a mut i32): Flow::proven silently skips
// self.outlive and g.bounds when depth == MAX_DEPTH (12) and returns Some(...) instead of failing.
// rustc --edition 2024 refuses (E0597). tovi36 accepts (debug and --release) and prints clobbered freed heap ("UUUU...").
trait Esc { fn esc(self) -> &'static str; }
struct W<T>(T);
struct Leaf<'a>(&'a str);
impl<T: Esc> Esc for W<T> { fn esc(self) -> &'static str { self.0.esc() } }
impl<'a> Esc for Leaf<'a> where 'a: 'static { fn esc(self) -> &'static str { self.0 } }
fn leak() -> &'static str {
    let s = String::from("dangling_depth12_outlive_1234");
    let x = W(W(W(W(W(W(W(W(W(W(W(W(Leaf(s.as_str())))))))))))));
    x.esc()
}
fn main() {
    let r = leak();
    let _clobber = vec![String::from("UUUUUUUUUUUUUUUUUUUUUUUUUUUUU"); 100];
    println!("{}", r);
}
