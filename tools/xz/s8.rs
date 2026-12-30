use std::thread;
struct D(i64, f64, String);
impl D { fn new(n: i64, x: f64) -> D { D(n, x, format!("s{n}")) } }
impl Drop for D { fn drop(&mut self) { println!("  drop {} {:.3} {}", self.0, self.1, self.2); } }
fn f0(n: i64, x: f64, d: &D) -> (i64, f64) {
    let mut w1: Vec<D> = (0..2i64).map(|q| D::new((q * 7 + (n & 7)) % 5 + 8000, x)).collect();
    w1.remove((((7i64)) & 63) as usize % 6);
    let x2 = ((5.93 + x) * (((((((n).wrapping_mul(n)) ^ (n))).max(((d.0).wrapping_add(n)).max(((n) ^ (n))))) & 7) as f64));
    let v3 = 445 / (((((n) ^ (n))) & 31));
    let v4 = 513 % (((((((d.0).wrapping_sub(d.0)).wrapping_add((n).max(n))) ^ (n))) & 15));
    println!("  f0 {} {:.3}", n ^ d.0 ^ v3 ^ v4, x + d.1 + x2);
    ((((v4).max(((v3) >> 3))) ^ (((((v3) ^ (v4))) ^ ((10i64))))), (d.1 + (((n) & 31) as f64)))
}
fn main() { for i in 0..3i64 { let r = thread::spawn(move || { let q = D::new(i + 1, 0.25); f0(i * 4 + 4, i as f64 * 0.5 + 1.0, &q) }).join(); println!("{:?}", r.ok()); } }
