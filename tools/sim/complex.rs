// Complex numbers: a Fourier transform and back.
use std::ops::{Add, Mul, Sub};
#[derive(Clone, Copy, Debug)]
struct Complex { re: f64, im: f64 }
impl Add for Complex { type Output = Self; fn add(self, o: Self) -> Self { Complex { re: self.re + o.re, im: self.im + o.im } } }
impl Sub for Complex { type Output = Self; fn sub(self, o: Self) -> Self { Complex { re: self.re - o.re, im: self.im - o.im } } }
impl Mul for Complex { type Output = Self; fn mul(self, o: Self) -> Self { Complex { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re } } }

fn transform(a: &mut [Complex], back: bool) {
    let n = a.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 { j ^= bit; bit >>= 1; }
        j |= bit;
        if i < j { a.swap(i, j); }
    }
    let mut len = 2;
    while len <= n {
        let angle = 2.0 * std::f64::consts::PI / len as f64 * if back { -1.0 } else { 1.0 };
        let w = Complex { re: angle.cos(), im: angle.sin() };
        let mut i = 0;
        while i < n {
            let mut t = Complex { re: 1.0, im: 0.0 };
            for k in 0..len / 2 {
                let u = a[i + k];
                let v = a[i + k + len / 2] * t;
                a[i + k] = u + v;
                a[i + k + len / 2] = u - v;
                t = t * w;
            }
            i += len;
        }
        len <<= 1;
    }
    if back { for x in a.iter_mut() { x.re /= n as f64; x.im /= n as f64; } }
}

fn main() {
    let mut a: Vec<Complex> = (0..4096).map(|i| Complex { re: ((i * 37) % 101) as f64 * 0.1, im: ((i * 11) % 7) as f64 }).collect();
    for _ in 0..150 {
        transform(&mut a, false);
        transform(&mut a, true);
    }
    let sum = a.iter().fold(Complex { re: 0.0, im: 0.0 }, |s, &x| s + x);
    println!("{:.9} {:.9} {:?}", sum.re, sum.im, a[17]);
}
