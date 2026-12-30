//! Rational numbers and polynomials over any ring, with parsing and printing.
use std::cmp::Ordering;
use std::fmt::{self, Debug, Display};
use std::ops::{Add, AddAssign, Div, Mul, MulAssign, Neg, Sub};
use std::str::FromStr;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ratio { num: i64, den: i64 }
const fn gcd(a: i64, b: i64) -> i64 { if b == 0 { a.abs() } else { gcd(b, a % b) } }
impl Ratio {
    pub const ZERO: Self = Self::new(0, 1);
    pub const HALF: Self = Self::new(2, 4);
    pub const fn new(num: i64, den: i64) -> Self {
        assert!(den != 0, "denominator is zero");
        let g = gcd(num, den) * den.signum();
        Ratio { num: num / g, den: den / g }
    }
    pub fn floor(self) -> i64 { self.num.div_euclid(self.den) }
    pub fn recip(self) -> Option<Self> { (self.num != 0).then(|| Ratio::new(self.den, self.num)) }
    pub fn approximate(x: f64, max: i64) -> Self {
        let (mut lo, mut hi) = ((x.floor() as i64, 1), (x.floor() as i64 + 1, 1));
        loop {
            let mid = (lo.0 + hi.0, lo.1 + hi.1);
            if mid.1 > max { break }
            match (mid.0 as f64 / mid.1 as f64).partial_cmp(&x) { Some(Ordering::Less) => lo = mid, Some(Ordering::Greater) => hi = mid, _ => return Ratio::new(mid.0, mid.1) }
        }
        let near = |(n, d): (i64, i64)| (n as f64 / d as f64 - x).abs();
        let (n, d) = if near(lo) <= near(hi) { lo } else { hi };
        Ratio::new(n, d)
    }
}
impl From<i64> for Ratio { fn from(n: i64) -> Self { Ratio::new(n, 1) } }
impl From<Ratio> for f64 { fn from(r: Ratio) -> f64 { r.num as f64 / r.den as f64 } }
impl Add for Ratio { type Output = Self; fn add(self, o: Self) -> Self { Ratio::new(self.num * o.den + o.num * self.den, self.den * o.den) } }
impl Neg for Ratio { type Output = Self; fn neg(self) -> Self { Ratio { num: -self.num, ..self } } }
impl Sub for Ratio { type Output = Self; fn sub(self, o: Self) -> Self { self + -o } }
impl Mul for Ratio { type Output = Self; fn mul(self, o: Self) -> Self { Ratio::new(self.num * o.num, self.den * o.den) } }
impl Div for Ratio { type Output = Self; fn div(self, o: Self) -> Self { self * o.recip().expect("division by zero") } }
impl PartialOrd for Ratio { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
impl Ord for Ratio { fn cmp(&self, o: &Self) -> Ordering { (i128::from(self.num) * i128::from(o.den)).cmp(&(i128::from(o.num) * i128::from(self.den))) } }
impl Display for Ratio { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { if self.den == 1 { Display::fmt(&self.num, f) } else { f.pad(&format!("{}/{}", self.num, self.den)) } } }
impl Debug for Ratio { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { Display::fmt(self, f) } }
impl FromStr for Ratio {
    type Err = Box<dyn std::error::Error + Send + Sync>;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().split_once('/') {
            Some((_, d)) if d.trim().parse::<i64>()? == 0 => Err("zero below the line".into()),
            Some((n, d)) => Ok(Ratio::new(n.trim().parse()?, d.trim().parse()?)),
            None => Ok(s.trim().parse::<i64>().map(Ratio::from)?),
        }
    }
}

pub trait Ring: Clone + PartialEq + From<i64> + Add<Output = Self> + Mul<Output = Self> + Neg<Output = Self> { fn is_zero(&self) -> bool { *self == Self::from(0) } }
impl Ring for Ratio {}
impl Ring for i64 {}

#[derive(Clone, PartialEq, Debug)]
pub struct Poly<R>(Vec<R>);
impl<R: Ring> Poly<R> {
    fn trimmed(mut v: Vec<R>) -> Self { while v.last().is_some_and(R::is_zero) { v.pop(); } Poly(v) }
    pub fn of<T: Into<R>, const N: usize>(c: [T; N]) -> Self { Self::trimmed(c.into_iter().map(Into::into).collect()) }
    pub fn degree(&self) -> Option<usize> { self.0.len().checked_sub(1) }
    pub fn eval(&self, x: &R) -> R { self.0.iter().rfold(R::from(0), |acc, c| acc * x.clone() + c.clone()) }
    pub fn derive(&self) -> Self { Poly(self.0.iter().zip(0i64..).skip(1).map(|(c, i)| c.clone() * i.into()).collect()) }
    pub fn compose(&self, inner: &Self) -> Self { self.0.iter().rev().fold(Poly(vec![]), |acc, c| acc * inner.clone() + Poly::trimmed(vec![c.clone()])) }
}
impl<R: Ring> Add for Poly<R> {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        let (mut long, short) = if self.0.len() >= o.0.len() { (self.0, o.0) } else { (o.0, self.0) };
        for (a, b) in long.iter_mut().zip(short) { *a = a.clone() + b; }
        Self::trimmed(long)
    }
}
impl<R: Ring> AddAssign for Poly<R> { fn add_assign(&mut self, o: Self) { *self = std::mem::replace(self, Poly(Vec::new())) + o; } }
impl<R: Ring> Mul for Poly<R> {
    type Output = Self;
    fn mul(self, o: Self) -> Self {
        let mut out = vec![R::from(0); (self.0.len() + o.0.len()).saturating_sub(1)];
        for (i, a) in self.0.iter().enumerate() { for (j, b) in o.0.iter().enumerate() { out[i + j] = out[i + j].clone() + a.clone() * b.clone(); } }
        Self::trimmed(out)
    }
}
impl<R: Ring> MulAssign<R> for Poly<R> { fn mul_assign(&mut self, k: R) { self.0.iter_mut().for_each(|c| *c = c.clone() * k.clone()); } }
impl<R: Ring + Display + PartialOrd> Display for Poly<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for (i, c) in self.0.iter().enumerate().rev().filter(|(_, c)| !c.is_zero()) {
            let negative = *c < R::from(0);
            let size = if negative { -c.clone() } else { c.clone() };
            f.write_str(match (first, negative) { (true, true) => "-", (true, false) => "", (false, true) => " - ", (false, false) => " + " })?;
            if i == 0 || size != R::from(1) { write!(f, "{size}")?; }
            match i { 0 => {} 1 => f.write_str("x")?, _ => write!(f, "x^{i}")? }
            first = false;
        }
        if first { f.write_str("0") } else { Ok(()) }
    }
}
impl Poly<Ratio> {
    pub fn div_rem(&self, by: &Self) -> (Self, Self) {
        let (mut rest, mut quotient) = (self.0.clone(), vec![Ratio::ZERO; self.0.len().saturating_sub(by.0.len()) + 1]);
        let lead = *by.0.last().expect("division by the zero polynomial");
        while rest.len() >= by.0.len() {
            let (k, at) = (*rest.last().unwrap() / lead, rest.len() - by.0.len());
            quotient[at] = k;
            for (r, b) in rest[at..].iter_mut().zip(&by.0) { *r = *r - k * *b; }
            rest.pop();
        }
        (Self::trimmed(quotient), Self::trimmed(rest))
    }
    pub fn integral(&self) -> Self { Poly(std::iter::once(Ratio::ZERO).chain(self.0.iter().enumerate().map(|(i, &c)| c / (i as i64 + 1).into())).collect()) }
    pub fn roots(&self) -> Vec<Ratio> {
        let Some(&low) = self.0.iter().find(|c| !c.is_zero()) else { return vec![] };
        let (a, b) = (low.num.abs(), self.0[self.0.len() - 1].num.abs());
        let mut found: Vec<Ratio> = (1..=a).filter(|n| a % n == 0).flat_map(|n| (1..=b).filter(move |d| b % d == 0).flat_map(move |d| [Ratio::new(n, d), Ratio::new(-n, d)])).chain([Ratio::ZERO]).filter(|r| self.eval(r).is_zero()).collect();
        found.sort_unstable();
        found.dedup();
        found
    }
}

fn main() {
    println!("{} {} {:?} {:>8}|", Ratio::new(6, -8), Ratio::HALF, Ratio::new(-7, 2).floor(), Ratio::new(1, 3));
    println!("{} {:.6}", Ratio::approximate(std::f64::consts::PI, 1000), f64::from(Ratio::approximate(std::f64::consts::PI, 1000)));
    for s in ["3/6", " 5 ", "1/0", "x/2", "1/"] { match s.parse::<Ratio>() { Ok(r) => println!("{s:?} = {r}"), Err(e) => println!("{s:?}: {e}") } }
    let p: Poly<Ratio> = Poly::of([-6, 11, -6, 1]);
    let q = Poly::of([Ratio::new(-1, 2), Ratio::from(1)]);
    println!("p = {p}; q = {q}; p*q = {}", p.clone() * q.clone());
    let (d, r) = p.div_rem(&q);
    println!("p / q = {d} rest {r}; {}", d.clone() * q.clone() + r.clone() == p);
    println!("p' = {}; P = {}; p(q) = {}", p.derive(), p.integral(), p.compose(&q));
    println!("{:?} {:?}", p.roots(), (Poly::<Ratio>::of([1, -5, 6]) * Poly::of([0, 1])).roots());
    let mut n = Poly::<i64>::of([1, 1]);
    for _ in 0..3 { n = n.clone() * n; }
    println!("{n}\n{:?} {:?} {}", n.degree(), Poly::<i64>::of([0, 0]).degree(), n.eval(&2));
    n *= -2;
    n += Poly::of([2i64]);
    println!("{n}");
    println!("{:?}", [Ratio::new(1, 3), Ratio::new(-1, 2), Ratio::new(2, 7)].iter().max());
}
