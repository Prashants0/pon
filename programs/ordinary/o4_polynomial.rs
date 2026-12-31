// Polynomials over any ring: integers, integers modulo a prime, and fractions, through one trait with constants.
use std::fmt::{self, Debug, Display};
use std::ops::{Add, Mul, Neg, Sub};

trait Ring: Copy + PartialEq + Debug + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Neg<Output = Self> {
    const ZERO: Self;
    const ONE: Self;
    fn from_int(n: i64) -> Self;
    fn is_negative(&self) -> bool {
        false
    }
}

trait Field: Ring {
    fn inverse(self) -> Option<Self>;
}

impl Ring for i64 {
    const ZERO: i64 = 0;
    const ONE: i64 = 1;
    fn from_int(n: i64) -> i64 {
        n
    }
    fn is_negative(&self) -> bool {
        *self < 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Mod<const M: u64>(u64);

impl<const M: u64> Add for Mod<M> {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Mod((self.0 + o.0) % M)
    }
}
impl<const M: u64> Sub for Mod<M> {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Mod((self.0 + M - o.0) % M)
    }
}
impl<const M: u64> Mul for Mod<M> {
    type Output = Self;
    fn mul(self, o: Self) -> Self {
        Mod(self.0 * o.0 % M)
    }
}
impl<const M: u64> Neg for Mod<M> {
    type Output = Self;
    fn neg(self) -> Self {
        Mod((M - self.0) % M)
    }
}
impl<const M: u64> Ring for Mod<M> {
    const ZERO: Self = Mod(0);
    const ONE: Self = Mod(1 % M);
    fn from_int(n: i64) -> Self {
        Mod(n.rem_euclid(M as i64) as u64)
    }
}
impl<const M: u64> Field for Mod<M> {
    fn inverse(self) -> Option<Self> {
        // Fermat: a^(M-2), for a prime M.
        if self.0 == 0 {
            return None;
        }
        let (mut base, mut exp, mut acc) = (self, M - 2, Self::ONE);
        while exp > 0 {
            if exp & 1 == 1 {
                acc = acc * base;
            }
            base = base * base;
            exp >>= 1;
        }
        Some(acc)
    }
}
impl<const M: u64> Display for Mod<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Clone, PartialEq, Debug)]
struct Poly<R> {
    /// The coefficient of x^i is at i; the last one is not zero.
    coeffs: Vec<R>,
}

impl<R: Ring> Poly<R> {
    fn new(mut coeffs: Vec<R>) -> Self {
        while coeffs.last() == Some(&R::ZERO) {
            coeffs.pop();
        }
        Poly { coeffs }
    }
    fn from_ints(ints: &[i64]) -> Self {
        Poly::new(ints.iter().map(|&n| R::from_int(n)).collect())
    }
    fn degree(&self) -> Option<usize> {
        self.coeffs.len().checked_sub(1)
    }
    fn coeff(&self, i: usize) -> R {
        self.coeffs.get(i).copied().unwrap_or(R::ZERO)
    }
    fn eval(&self, x: R) -> R {
        self.coeffs.iter().rev().fold(R::ZERO, |acc, &c| acc * x + c)
    }
    fn derivative(&self) -> Self {
        Poly::new(self.coeffs.iter().enumerate().skip(1).map(|(i, &c)| c * R::from_int(i as i64)).collect())
    }
    fn scale(&self, by: R, shift: usize) -> Self {
        let mut coeffs = vec![R::ZERO; shift];
        coeffs.extend(self.coeffs.iter().map(|&c| c * by));
        Poly::new(coeffs)
    }
    fn pow(&self, n: u32) -> Self {
        (0..n).fold(Poly::new(vec![R::ONE]), |acc, _| &acc * self)
    }
}

impl<R: Field> Poly<R> {
    fn div_rem(&self, by: &Self) -> Option<(Self, Self)> {
        let lead = by.coeffs.last()?.inverse()?;
        let mut quotient = vec![R::ZERO; (self.coeffs.len() + 1).saturating_sub(by.coeffs.len())];
        let mut rest = self.clone();
        while let (Some(d), Some(bd)) = (rest.degree(), by.degree()) {
            if d < bd {
                break;
            }
            let factor = rest.coeffs[d] * lead;
            quotient[d - bd] = factor;
            rest = &rest - &by.scale(factor, d - bd);
        }
        Some((Poly::new(quotient), rest))
    }
    fn gcd(&self, other: &Self) -> Self {
        let (mut a, mut b) = (self.clone(), other.clone());
        while let Some((_, r)) = a.div_rem(&b) {
            a = std::mem::replace(&mut b, r);
        }
        match a.coeffs.last().and_then(|l| l.inverse()) {
            Some(inv) => a.scale(inv, 0),
            None => a,
        }
    }
    fn roots(&self, candidates: impl Iterator<Item = R>) -> Vec<R> {
        candidates.filter(|&x| self.eval(x) == R::ZERO).collect()
    }
}

impl<R: Ring> Add for &Poly<R> {
    type Output = Poly<R>;
    fn add(self, other: &Poly<R>) -> Poly<R> {
        Poly::new((0..self.coeffs.len().max(other.coeffs.len())).map(|i| self.coeff(i) + other.coeff(i)).collect())
    }
}
impl<R: Ring> Sub for &Poly<R> {
    type Output = Poly<R>;
    fn sub(self, other: &Poly<R>) -> Poly<R> {
        Poly::new((0..self.coeffs.len().max(other.coeffs.len())).map(|i| self.coeff(i) - other.coeff(i)).collect())
    }
}
impl<R: Ring> Mul for &Poly<R> {
    type Output = Poly<R>;
    fn mul(self, other: &Poly<R>) -> Poly<R> {
        if self.coeffs.is_empty() || other.coeffs.is_empty() {
            return Poly::new(vec![]);
        }
        let mut out = vec![R::ZERO; self.coeffs.len() + other.coeffs.len() - 1];
        for (i, &a) in self.coeffs.iter().enumerate() {
            for (j, &b) in other.coeffs.iter().enumerate() {
                out[i + j] = out[i + j] + a * b;
            }
        }
        Poly::new(out)
    }
}

impl<R: Ring + Display> Display for Poly<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.coeffs.is_empty() {
            return f.write_str("0");
        }
        let mut first = true;
        for (i, &c) in self.coeffs.iter().enumerate().rev() {
            if c == R::ZERO {
                continue;
            }
            let (sign, magnitude) = if c.is_negative() { ("-", -c) } else { ("+", c) };
            match (first, sign) {
                (true, "-") => f.write_str("-")?,
                (true, _) => {}
                (false, s) => write!(f, " {s} ")?,
            }
            first = false;
            match (i, magnitude == R::ONE) {
                (0, _) => write!(f, "{magnitude}")?,
                (1, true) => f.write_str("x")?,
                (1, false) => write!(f, "{magnitude}x")?,
                (_, true) => write!(f, "x^{i}")?,
                (_, false) => write!(f, "{magnitude}x^{i}")?,
            }
        }
        Ok(())
    }
}

fn main() {
    let p: Poly<i64> = Poly::from_ints(&[-6, 11, -6, 1]);
    let q: Poly<i64> = Poly::from_ints(&[1, 0, -1]);
    println!("p = {p}\nq = {q}");
    println!("p + q = {}\np - q = {}\np * q = {}", &p + &q, &p - &q, &p * &q);
    println!("p' = {}, p'' = {}, p'''' = {}", p.derivative(), p.derivative().derivative(), p.derivative().derivative().derivative().derivative());
    println!("p at 0..5: {:?}; degree {:?} and {:?}", (0..5).map(|x| p.eval(x)).collect::<Vec<_>>(), p.degree(), Poly::<i64>::new(vec![0, 0]).degree());
    println!("(x + 1)^5 = {}", Poly::<i64>::from_ints(&[1, 1]).pow(5));
    println!("(x - 1)^4 = {}", Poly::<i64>::from_ints(&[-1, 1]).pow(4));

    type F7 = Mod<7>;
    let a: Poly<F7> = Poly::from_ints(&[-6, 11, -6, 1]);
    let b: Poly<F7> = Poly::from_ints(&[-2, 1]);
    println!("mod 7: a = {a}, b = {b}");
    let (quotient, rest) = a.div_rem(&b).unwrap();
    println!("a / b = {quotient} rest {rest}; check {}", &(&quotient * &b) + &rest == a);
    println!("roots of a mod 7: {:?}", a.roots((0..7).map(F7::from_int)).iter().map(|r| r.0).collect::<Vec<_>>());
    let c: Poly<F7> = Poly::from_ints(&[3, 4, 1]);
    println!("gcd(a, {c}) = {}", a.gcd(&c));
    println!("gcd(a, a') = {}", a.gcd(&a.derivative()));
    println!("inverses mod 7: {:?}", (0..7).map(|n| F7::from_int(n).inverse().map(|i| i.0)).collect::<Vec<_>>());
    println!("division by zero: {:?}", a.div_rem(&Poly::new(vec![])).is_none());

    type F101 = Mod<101>;
    let secret: Poly<F101> = Poly::from_ints(&[42, 17, 5]);
    let shares: Vec<(i64, u64)> = (1..=4).map(|x| (x, secret.eval(F101::from_int(x)).0)).collect();
    println!("shares of the secret 42: {shares:?}");
    // Lagrange interpolation at 0 from three shares gives the secret back.
    let used = &shares[1..];
    let recovered = used.iter().fold(F101::ZERO, |sum, &(xi, yi)| {
        let weight = used.iter().filter(|&&(xj, _)| xj != xi).fold(F101::ONE, |w, &(xj, _)| {
            w * F101::from_int(-xj) * F101::from_int(xi - xj).inverse().unwrap()
        });
        sum + F101::from_int(yi as i64) * weight
    });
    println!("recovered from three shares: {recovered}");
    println!("{} | {} | {}", Poly::<i64>::from_ints(&[0, -1]), Poly::<i64>::from_ints(&[5]), Poly::<F7>::from_ints(&[7, 14]));
}
