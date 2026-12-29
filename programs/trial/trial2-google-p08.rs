use std::fmt;

const BASE: u64 = 1_000_000_000;

#[derive(Clone, PartialEq, Eq)]
struct BigUint {
    limbs: Vec<u32>, // little-endian base 10^9
}

impl BigUint {
    fn from_u64(mut v: u64) -> Self {
        let mut limbs = Vec::new();
        while v > 0 {
            limbs.push((v % BASE) as u32);
            v /= BASE;
        }
        Self { limbs }
    }

    fn trim(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
    }

    fn add(&self, other: &Self) -> Self {
        let n = self.limbs.len().max(other.limbs.len());
        let mut out = Vec::with_capacity(n + 1);
        let mut carry = 0u64;
        for i in 0..n {
            let a = *self.limbs.get(i).unwrap_or(&0) as u64;
            let b = *other.limbs.get(i).unwrap_or(&0) as u64;
            let s = a + b + carry;
            out.push((s % BASE) as u32);
            carry = s / BASE;
        }
        if carry > 0 { out.push(carry as u32); }
        Self { limbs: out }
    }

    fn mul_u64(&self, k: u64) -> Self {
        if k == 0 || self.limbs.is_empty() { return Self { limbs: Vec::new() }; }
        let mut out = Vec::with_capacity(self.limbs.len() + 2);
        let mut carry = 0u64;
        for &d in &self.limbs {
            let p = d as u64 * k + carry;
            out.push((p % BASE) as u32);
            carry = p / BASE;
        }
        while carry > 0 {
            out.push((carry % BASE) as u32);
            carry /= BASE;
        }
        Self { limbs: out }
    }

    fn mul(&self, other: &Self) -> Self {
        if self.limbs.is_empty() || other.limbs.is_empty() {
            return Self { limbs: Vec::new() };
        }
        let mut out = vec![0u32; self.limbs.len() + other.limbs.len()];
        for (i, &a) in self.limbs.iter().enumerate() {
            let mut carry = 0u64;
            for (j, &b) in other.limbs.iter().enumerate() {
                let prod = a as u64 * b as u64 + out[i + j] as u64 + carry;
                out[i + j] = (prod % BASE) as u32;
                carry = prod / BASE;
            }
            out[i + other.limbs.len()] = (out[i + other.limbs.len()] as u64 + carry) as u32;
        }
        let mut res = Self { limbs: out };
        res.trim();
        res
    }

    fn pow(&self, mut exp: u32) -> Self {
        let mut base = self.clone();
        let mut acc = Self::from_u64(1);
        while exp > 0 {
            if exp & 1 == 1 { acc = acc.mul(&base); }
            exp >>= 1;
            if exp > 0 { base = base.mul(&base); }
        }
        acc
    }

    fn factorial(n: u64) -> Self {
        let mut acc = Self::from_u64(1);
        for k in 2..=n { acc = acc.mul_u64(k); }
        acc
    }
}

impl fmt::Display for BigUint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.limbs.is_empty() { return f.write_str("0"); }
        let mut it = self.limbs.iter().rev();
        write!(f, "{}", it.next().unwrap())?;
        for limb in it { write!(f, "{limb:09}")?; }
        Ok(())
    }
}

fn preview(n: &BigUint) -> String {
    let s = n.to_string();
    if s.len() <= 52 {
        format!("{s} ({} digits)", s.len())
    } else {
        format!("{}...{} ({} digits)", &s[..24], &s[s.len() - 24..], s.len())
    }
}

fn main() {
    let f100 = BigUint::factorial(100);
    let f200 = BigUint::factorial(200);
    let p2_512 = BigUint::from_u64(2).pow(512);
    let p3_250 = BigUint::from_u64(3).pow(250);
    let sum = f100.add(&p2_512);
    let a = BigUint::from_u64(2).pow(256);
    let b = BigUint::from_u64(3).pow(150);
    let prod = a.mul(&b);

    // Identities to verify exactness across hundreds of digits
    let sq_pow_ok = a.mul(&a) == p2_512;
    let lhs = a.add(&b).pow(2);
    let rhs = a.mul(&a).add(&a.mul(&b).mul_u64(2)).add(&b.mul(&b));
    let binomial_ok = lhs == rhs;
    let mut fact_check = f100.clone();
    for k in 101..=200 { fact_check = fact_check.mul_u64(k); }
    let fact_ok = fact_check == f200;

    println!("=== Arbitrary-Precision Unsigned Arithmetic ===");
    println!("100!             = {}", preview(&f100));
    println!("200!             = {}", preview(&f200));
    println!("2^512            = {}", preview(&p2_512));
    println!("3^250            = {}", preview(&p3_250));
    println!("100! + 2^512     = {}", preview(&sum));
    println!("2^256 * 3^150    = {}", preview(&prod));
    println!("Full 2^512       = {p2_512}");
    println!("--- Verification ---");
    println!("(2^256)^2 == 2^512            : {sq_pow_ok}");
    println!("(a+b)^2 == a^2 + 2ab + b^2    : {binomial_ok}");
    println!("100! * prod(101..=200) == 200!: {fact_ok}");
}
