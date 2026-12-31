// The same crash with structs that are handed on
#[derive(Clone, Copy)]
struct T { a: f64, b: f64, c: f64, d: f64, e: f64, f: f64 }
impl T {
    fn new(n: usize) -> T { let x = n as f64; T { a: x, b: x + 1.0, c: x + 2.0, d: x + 3.0, e: x + 4.0, f: x + 5.0 } }
    fn mul(&self, o: &T) -> T { T { a: self.e + o.e, b: self.e + o.c + 1.0, c: self.e + o.f + 2.0, d: self.d + o.a + 3.0, e: self.d + o.f + 4.0, f: self.e + o.e + 5.0 } }
}
fn run(k: usize, n: usize) -> f64 {
    let b = T::new(k + 5);
    let r = T::new(k);
    let mut t = T::new(k + 1);
    for _ in 0..n { t = r.mul(&t); t = b.mul(&t); }
    t.a + t.b * 2.0 + t.c * 3.0 + t.d * 5.0 + t.e * 7.0 + t.f * 11.0
}
fn main() { let n = std::env::args().count(); println!("{} {}", run(n, 3), run(n + 1, 0)); }
