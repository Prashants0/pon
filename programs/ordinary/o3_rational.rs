//! Exact fractions with operator overloading, continued fractions, Egyptian fractions and Bernoulli numbers.
use std::cmp::Ordering;
use std::fmt;
use std::iter::{Product, Sum};
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub};
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ratio {
    num: i128,
    den: i128,
}

fn gcd(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Ratio {
    pub const ZERO: Ratio = Ratio { num: 0, den: 1 };
    pub const ONE: Ratio = Ratio { num: 1, den: 1 };

    pub fn new(num: i128, den: i128) -> Ratio {
        assert!(den != 0, "denominator is zero");
        let g = gcd(num, den).max(1) * den.signum();
        Ratio { num: num / g, den: den / g }
    }

    pub fn checked_new(num: i128, den: i128) -> Option<Ratio> {
        if den == 0 { None } else { Some(Ratio::new(num, den)) }
    }

    pub fn recip(self) -> Ratio {
        Ratio::new(self.den, self.num)
    }

    pub fn floor(self) -> i128 {
        self.num.div_euclid(self.den)
    }

    pub fn abs(self) -> Ratio {
        Ratio { num: self.num.abs(), den: self.den }
    }

    pub fn pow(self, exp: i32) -> Ratio {
        let base = if exp < 0 { self.recip() } else { self };
        (0..exp.unsigned_abs()).fold(Ratio::ONE, |acc, _| acc * base)
    }

    pub fn to_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }

    pub fn continued_fraction(self) -> Vec<i128> {
        let mut terms = vec![];
        let mut x = self;
        loop {
            let whole = x.floor();
            terms.push(whole);
            let rest = x - Ratio::from(whole);
            if rest == Ratio::ZERO {
                return terms;
            }
            x = rest.recip();
        }
    }

    pub fn from_continued_fraction(terms: &[i128]) -> Ratio {
        terms.iter().rev().fold(None, |acc: Option<Ratio>, &t| Some(Ratio::from(t) + acc.map_or(Ratio::ZERO, Ratio::recip))).unwrap_or(Ratio::ZERO)
    }

    /// Greedy sum of distinct unit fractions; `self` must be between 0 and 1.
    pub fn egyptian(self) -> Vec<i128> {
        let mut rest = self;
        let mut dens = Vec::new();
        while rest.num != 0 {
            let d = (rest.den + rest.num - 1) / rest.num;
            dens.push(d);
            rest = rest - Ratio::new(1, d);
        }
        dens
    }

    /// The best fraction close to `x` with a denominator of at most `max_den`.
    pub fn approximate(x: f64, max_den: i128) -> Ratio {
        let (mut p0, mut q0, mut p1, mut q1) = (0i128, 1i128, 1i128, 0i128);
        let mut value = x;
        loop {
            let a = value.floor() as i128;
            let (p2, q2) = (a * p1 + p0, a * q1 + q0);
            if q2 > max_den {
                break;
            }
            (p0, q0, p1, q1) = (p1, q1, p2, q2);
            let fraction = value - a as f64;
            if fraction.abs() < 1e-12 {
                break;
            }
            value = 1.0 / fraction;
        }
        Ratio::new(p1, q1)
    }
}

impl From<i128> for Ratio {
    fn from(n: i128) -> Self {
        Ratio { num: n, den: 1 }
    }
}

impl From<i32> for Ratio {
    fn from(n: i32) -> Self {
        Ratio { num: n.into(), den: 1 }
    }
}

impl fmt::Display for Ratio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.den == 1 {
            write!(f, "{}", self.num)
        } else {
            write!(f, "{}/{}", self.num, self.den)
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum ParseRatioError {
    Empty,
    BadNumber(String),
    ZeroDenominator,
}

impl FromStr for Ratio {
    type Err = ParseRatioError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim();
        if s.is_empty() {
            return Err(ParseRatioError::Empty);
        }
        let int = |t: &str| t.trim().parse::<i128>().map_err(|_| ParseRatioError::BadNumber(t.trim().to_string()));
        if let Some((n, d)) = s.split_once('/') {
            Ratio::checked_new(int(n)?, int(d)?).ok_or(ParseRatioError::ZeroDenominator)
        } else if let Some((whole, frac)) = s.split_once('.') {
            let scale = 10i128.pow(frac.len() as u32);
            let sign = if whole.starts_with('-') { -1 } else { 1 };
            let whole = if whole.is_empty() || whole == "-" { 0 } else { int(whole)? };
            Ok(Ratio::new(whole * scale + sign * int(frac)?, scale))
        } else {
            int(s).map(Ratio::from)
        }
    }
}

impl Add for Ratio {
    type Output = Ratio;
    fn add(self, rhs: Ratio) -> Ratio {
        let g = gcd(self.den, rhs.den);
        Ratio::new(self.num * (rhs.den / g) + rhs.num * (self.den / g), self.den / g * rhs.den)
    }
}

impl Sub for Ratio {
    type Output = Ratio;
    fn sub(self, rhs: Ratio) -> Ratio {
        self + -rhs
    }
}

impl Mul for Ratio {
    type Output = Ratio;
    fn mul(self, rhs: Ratio) -> Ratio {
        let (g1, g2) = (gcd(self.num, rhs.den).max(1), gcd(rhs.num, self.den).max(1));
        Ratio::new((self.num / g1) * (rhs.num / g2), (self.den / g2) * (rhs.den / g1))
    }
}

impl Div for Ratio {
    type Output = Ratio;
    fn div(self, rhs: Ratio) -> Ratio {
        self * rhs.recip()
    }
}

impl Neg for Ratio {
    type Output = Ratio;
    fn neg(self) -> Ratio {
        Ratio { num: -self.num, den: self.den }
    }
}

impl AddAssign for Ratio {
    fn add_assign(&mut self, rhs: Ratio) {
        *self = *self + rhs;
    }
}

impl Mul<i128> for Ratio {
    type Output = Ratio;
    fn mul(self, rhs: i128) -> Ratio {
        self * Ratio::from(rhs)
    }
}

impl PartialOrd for Ratio {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Ratio {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.num * other.den).cmp(&(other.num * self.den))
    }
}

impl Sum for Ratio {
    fn sum<I: Iterator<Item = Ratio>>(iter: I) -> Ratio {
        iter.fold(Ratio::ZERO, Add::add)
    }
}

impl<'a> Sum<&'a Ratio> for Ratio {
    fn sum<I: Iterator<Item = &'a Ratio>>(iter: I) -> Ratio {
        iter.copied().sum()
    }
}

impl Product for Ratio {
    fn product<I: Iterator<Item = Ratio>>(iter: I) -> Ratio {
        iter.fold(Ratio::ONE, |a, b| a * b)
    }
}

fn binomial(n: u32, k: u32) -> Ratio {
    (0..k).map(|i| Ratio::new((n - i).into(), (i + 1).into())).product()
}

fn bernoulli(count: usize) -> Vec<Ratio> {
    let mut b: Vec<Ratio> = Vec::with_capacity(count);
    for m in 0..count as u32 {
        let sum: Ratio = (0..m).map(|k| binomial(m + 1, k) * b[k as usize]).sum();
        b.push(if m == 0 { Ratio::ONE } else { -sum / Ratio::from(m as i32 + 1) });
    }
    b
}

fn main() {
    let r = |s: &str| s.parse::<Ratio>().unwrap();
    let (a, b) = (r("3/4"), r("-5/6"));
    println!("{a} + {b} = {}", a + b);
    println!("{a} - {b} = {}", a - b);
    println!("{a} * {b} = {}", a * b);
    println!("{a} / {b} = {}", a / b);
    println!("({b})^3 = {}, ({b})^-2 = {}, |{b}| = {}, floor {}", b.pow(3), b.pow(-2), b.abs(), b.floor());
    println!("parsed: {} {} {} {} {}", r("6/-8"), r("0.125"), r("-2.50"), r(" 42 "), r("-.5"));
    for bad in ["", "1/0", "x/2", "1.5.2", "3/"] {
        println!("{bad:?}: {:?}", bad.parse::<Ratio>());
    }
    let harmonic: Ratio = (1..=20).map(|n| Ratio::new(1, n)).sum();
    println!("H(20) = {harmonic} ~ {:.6}", harmonic.to_f64());
    let mut values = vec![r("1/3"), r("2/7"), r("-1/2"), r("5/16"), r("0.3"), Ratio::ZERO, r("1/3")];
    values.sort();
    values.dedup();
    println!("sorted: {}", values.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" < "));
    println!("sum {} max {:?} min {}", values.iter().sum::<Ratio>(), values.iter().max(), values.iter().min().unwrap());
    let x = r("415/93");
    let cf = x.continued_fraction();
    println!("{x} = {cf:?} -> back {}", Ratio::from_continued_fraction(&cf));
    println!("-7/3 as continued fraction: {:?}", r("-7/3").continued_fraction());
    for (value, name) in [(std::f64::consts::PI, "pi"), (std::f64::consts::E, "e"), (2f64.sqrt(), "sqrt2"), (0.75, "0.75")] {
        let approx: Vec<String> = [10, 100, 1000, 100000]
            .iter()
            .map(|&max| Ratio::approximate(value, max))
            .map(|q| format!("{q} ({:+.1e})", q.to_f64() - value))
            .collect();
        println!("{name}: {}", approx.join(", "));
    }
    for q in ["4/13", "5/121", "2/3", "99/100"] {
        let parts = r(q).egyptian();
        let check: Ratio = parts.iter().map(|&d| Ratio::new(1, d)).sum();
        assert_eq!(check, r(q));
        println!("{q} = {}", parts.iter().map(|d| format!("1/{d}")).collect::<Vec<_>>().join(" + "));
    }
    let bern = bernoulli(21);
    for (i, value) in bern.iter().enumerate().filter(|(i, v)| *i < 2 || v.num != 0) {
        println!("B{i:<2} = {value:>12}");
    }
    let mut total = Ratio::ZERO;
    for k in 1..=10 {
        total += Ratio::new(1, k * (k + 1));
    }
    println!("telescoping sum: {total}; times 11: {}", total * 11);
    println!("binomial(52, 5) = {}", binomial(52, 5));
    println!("{}", Ratio::new(1, 0));
}
