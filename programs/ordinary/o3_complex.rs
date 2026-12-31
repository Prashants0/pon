//! Complex numbers: a Mandelbrot picture in text, roots of polynomials by Durand-Kerner, and a small FFT check.
use std::f64::consts::PI;
use std::fmt;
use std::ops::{Add, AddAssign, Div, Mul, MulAssign, Neg, Sub};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Complex {
    re: f64,
    im: f64,
}

const I: Complex = Complex { re: 0.0, im: 1.0 };

impl Complex {
    const fn new(re: f64, im: f64) -> Self {
        Complex { re, im }
    }

    fn from_polar(r: f64, theta: f64) -> Self {
        Complex::new(r * theta.cos(), r * theta.sin())
    }

    fn norm_sqr(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }

    fn arg(self) -> f64 {
        self.im.atan2(self.re)
    }

    fn conj(self) -> Self {
        Complex::new(self.re, -self.im)
    }

    fn powi(self, n: u32) -> Self {
        let mut result = Complex::new(1.0, 0.0);
        let mut base = self;
        let mut n = n;
        while n > 0 {
            if n & 1 == 1 {
                result *= base;
            }
            base *= base;
            n >>= 1;
        }
        result
    }

    fn sqrt(self) -> Self {
        Complex::from_polar(self.abs().sqrt(), self.arg() / 2.0)
    }
}

impl From<f64> for Complex {
    fn from(re: f64) -> Self {
        Complex::new(re, 0.0)
    }
}

macro_rules! impl_op {
    ($trait:ident, $method:ident, |$a:ident, $b:ident| $body:expr) => {
        impl $trait for Complex {
            type Output = Complex;
            fn $method(self, rhs: Complex) -> Complex {
                let ($a, $b) = (self, rhs);
                $body
            }
        }
        impl $trait<f64> for Complex {
            type Output = Complex;
            fn $method(self, rhs: f64) -> Complex {
                $trait::$method(self, Complex::from(rhs))
            }
        }
    };
}

impl_op!(Add, add, |a, b| Complex::new(a.re + b.re, a.im + b.im));
impl_op!(Sub, sub, |a, b| Complex::new(a.re - b.re, a.im - b.im));
impl_op!(Mul, mul, |a, b| Complex::new(a.re * b.re - a.im * b.im, a.re * b.im + a.im * b.re));
impl_op!(Div, div, |a, b| {
    let d = b.norm_sqr();
    Complex::new((a.re * b.re + a.im * b.im) / d, (a.im * b.re - a.re * b.im) / d)
});

impl Neg for Complex {
    type Output = Complex;
    fn neg(self) -> Complex {
        Complex::new(-self.re, -self.im)
    }
}

impl AddAssign for Complex {
    fn add_assign(&mut self, rhs: Complex) {
        *self = *self + rhs;
    }
}

impl MulAssign for Complex {
    fn mul_assign(&mut self, rhs: Complex) {
        *self = *self * rhs;
    }
}

impl fmt::Display for Complex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let precision = f.precision().unwrap_or(3);
        // Avoid printing "-0.000".
        let clean = |x: f64| if x.abs() < 0.5 * 10f64.powi(-(precision as i32)) { 0.0 } else { x };
        let (re, im) = (clean(self.re), clean(self.im));
        if im == 0.0 {
            write!(f, "{re:.precision$}")
        } else if re == 0.0 {
            write!(f, "{im:.precision$}i")
        } else {
            write!(f, "{re:.precision$}{}{:.precision$}i", if im < 0.0 { '-' } else { '+' }, im.abs())
        }
    }
}

fn mandelbrot_steps(c: Complex, limit: u32) -> Option<u32> {
    let mut z = Complex::default();
    for step in 0..limit {
        if z.norm_sqr() > 4.0 {
            return Some(step);
        }
        z = z * z + c;
    }
    None
}

fn mandelbrot(width: usize, height: usize) {
    const SHADES: &[u8] = b" .:-=+*#%";
    let mut inside = 0;
    let mut histogram = [0usize; 9];
    for row in 0..height {
        let line: String = (0..width)
            .map(|col| {
                let c = Complex::new(-2.2 + 3.2 * col as f64 / width as f64, -1.2 + 2.4 * (row as f64 + 0.5) / height as f64);
                match mandelbrot_steps(c, 200) {
                    None => {
                        inside += 1;
                        '@'
                    }
                    Some(steps) => {
                        let shade = ((steps as f64).ln() * 1.7) as usize;
                        let shade = shade.min(SHADES.len() - 1);
                        histogram[shade] += 1;
                        SHADES[shade] as char
                    }
                }
            })
            .collect();
        println!("{}", line.trim_end());
    }
    println!("{inside} of {} points inside; shades {histogram:?}", width * height);
}

/// Value of the polynomial with the given coefficients (highest power first).
fn horner(coefficients: &[Complex], x: Complex) -> Complex {
    coefficients.iter().fold(Complex::default(), |acc, &c| acc * x + c)
}

fn roots(coefficients: &[f64]) -> (Vec<Complex>, usize) {
    let lead = coefficients[0];
    let monic: Vec<Complex> = coefficients.iter().map(|&c| Complex::from(c / lead)).collect();
    let degree = monic.len() - 1;
    let mut roots: Vec<Complex> = (0..degree).map(|k| Complex::new(0.4, 0.9).powi(k as u32)).collect();
    for round in 1..=500 {
        let mut change: f64 = 0.0;
        for i in 0..degree {
            let mut denominator = Complex::from(1.0);
            for j in 0..degree {
                if i != j {
                    denominator *= roots[i] - roots[j];
                }
            }
            let delta = horner(&monic, roots[i]) / denominator;
            roots[i] = roots[i] - delta;
            change = change.max(delta.abs());
        }
        if change < 1e-13 {
            return (roots, round);
        }
    }
    (roots, 500)
}

fn dft(input: &[Complex], inverse: bool) -> Vec<Complex> {
    let n = input.len();
    let sign = if inverse { 1.0 } else { -1.0 };
    (0..n)
        .map(|k| {
            let mut sum = Complex::default();
            for (t, &x) in input.iter().enumerate() {
                sum += x * Complex::from_polar(1.0, sign * 2.0 * PI * (k * t) as f64 / n as f64);
            }
            if inverse { sum / n as f64 } else { sum }
        })
        .collect()
}

fn main() {
    let a = Complex::new(3.0, 4.0);
    let b = Complex::new(1.0, -2.0);
    println!("a = {a}, b = {b}");
    println!("a+b = {}, a-b = {}, a*b = {}, a/b = {}", a + b, a - b, a * b, a / b);
    println!("|a| = {}, arg(i) = {:.4}, conj(b) = {}, -a = {}", a.abs(), I.arg(), b.conj(), -a);
    println!("sqrt(-4) = {}, sqrt(i) = {:.5}, i^2 = {}, (1+i)^10 = {}", Complex::from(-4.0).sqrt(), I.sqrt(), I * I, (I + 1.0).powi(10));
    println!("e^(i pi) + 1 = {:.6}", Complex::from_polar(1.0, PI) + 1.0);
    println!("a*2 = {:.1}, a/2 = {:.2}, a-1 = {:.0}", a * 2.0, a / 2.0, a - 1.0);

    mandelbrot(72, 22);

    let polynomials: [(&str, &[f64]); 5] = [
        ("x^2 - 3x + 2", &[1.0, -3.0, 2.0]),
        ("x^2 + 1", &[1.0, 0.0, 1.0]),
        ("x^3 - 1", &[1.0, 0.0, 0.0, -1.0]),
        ("2x^4 - 10x^2 + 8", &[2.0, 0.0, -10.0, 0.0, 8.0]),
        ("x^5 - x - 1", &[1.0, 0.0, 0.0, 0.0, -1.0, -1.0]),
    ];
    for (name, coefficients) in polynomials {
        let (mut found, rounds) = roots(coefficients);
        found.sort_by(|p, q| p.re.total_cmp(&q.re).then(p.im.total_cmp(&q.im)));
        let complex: Vec<Complex> = coefficients.iter().copied().map(Complex::from).collect();
        let worst = found.iter().map(|&r| horner(&complex, r).abs()).fold(0.0, f64::max);
        let shown: Vec<String> = found.iter().map(|r| format!("{r:.4}")).collect();
        println!("{name}: [{}] after {rounds} rounds, residual below 1e-9: {}", shown.join(", "), worst < 1e-9);
    }

    let signal: Vec<Complex> = (0..16).map(|t| Complex::from((2.0 * PI * t as f64 / 8.0).sin() + 0.5 * (2.0 * PI * t as f64 / 4.0).cos())).collect();
    let spectrum = dft(&signal, false);
    let magnitudes: Vec<String> = spectrum.iter().map(|c| format!("{:.2}", c.abs())).collect();
    println!("spectrum: {}", magnitudes.join(" "));
    let back = dft(&spectrum, true);
    let error = signal.iter().zip(&back).map(|(x, y)| (*x - *y).abs()).fold(0.0f64, f64::max);
    println!("round trip error below 1e-12: {}", error < 1e-12);
    let energy_time: f64 = signal.iter().map(|c| c.norm_sqr()).sum();
    let energy_freq: f64 = spectrum.iter().map(|c| c.norm_sqr()).sum::<f64>() / 16.0;
    println!("energy {energy_time:.6} = {energy_freq:.6}");
}
