//! Arithmetic panics while values are in registers that must still be cleaned up.
use std::thread;
struct D(i64, String);
impl Drop for D { fn drop(&mut self) { println!("drop {} {}", self.0, self.1); } }
fn list(n: i64) -> Vec<D> { (0..n).map(|q| D(q, format!("text {q}"))).collect() }
#[inline(never)]
fn f(n: i64, k: i64) -> i64 {
    let mut a = list(n); let mut b = list(n + 1); let mut c = list(2);
    a.remove(0); b.remove(1); c.remove(0);
    let (x, y, z) = (a.len() as i64, b.len() as i64, c.len() as i64);
    let v = 445 / k;
    let u = (x * y + v) % (k - 5);
    u + a[0].0 * z + b[0].0 + c[0].0
}
fn main() {
    for (n, k) in [(3, 0), (3, 5), (2, 7)] { println!("{:?}", thread::spawn(move || f(n, k)).join().ok()); }
}
