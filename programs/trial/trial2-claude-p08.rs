//! Unsigned big numbers with addition, multiplication, powers and factorials.

use std::fmt;
use std::iter::Product;
use std::ops::{Add, Mul};
use std::str::FromStr;

const BASE: u64 = 1_000_000_000;
const BASE_DIGITS: usize = 9;

/// Limbs in base 10^9, least significant first, without leading zeros; zero has no limbs.
#[derive(Debug, Clone, PartialEq, Eq)]
struct BigUint {
    limbs: Vec<u32>,
}

impl BigUint {
    fn pow(&self, mut exponent: u32) -> BigUint {
        let mut base = self.clone();
        let mut result = BigUint::from(1);
        while exponent > 0 {
            if exponent % 2 == 1 {
                result = &result * &base;
            }
            base = &base * &base;
            exponent /= 2;
        }
        result
    }

    fn factorial(n: u64) -> BigUint {
        (1..=n).map(BigUint::from).product()
    }

    fn digit_sum(&self) -> u32 {
        self.to_string().bytes().map(|digit| u32::from(digit - b'0')).sum()
    }

    fn trimmed(mut limbs: Vec<u32>) -> BigUint {
        let used = limbs.iter().rposition(|&limb| limb != 0).map_or(0, |last| last + 1);
        limbs.truncate(used);
        BigUint { limbs }
    }
}

impl From<u64> for BigUint {
    fn from(mut value: u64) -> Self {
        let mut limbs = Vec::new();
        while value > 0 {
            limbs.push((value % BASE) as u32);
            value /= BASE;
        }
        BigUint { limbs }
    }
}

impl FromStr for BigUint {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text.is_empty() {
            return Err("no digits".to_string());
        }
        if let Some(bad) = text.chars().find(|c| !c.is_ascii_digit()) {
            return Err(format!("{bad:?} is not a digit"));
        }
        let limbs = text
            .as_bytes()
            .rchunks(BASE_DIGITS)
            .map(|chunk| chunk.iter().fold(0, |limb, digit| limb * 10 + u32::from(digit - b'0')))
            .collect();
        Ok(BigUint::trimmed(limbs))
    }
}

impl fmt::Display for BigUint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some((first, rest)) = self.limbs.split_last() else {
            return f.pad_integral(true, "", "0");
        };
        let mut digits = first.to_string();
        for limb in rest.iter().rev() {
            digits.push_str(&format!("{limb:0width$}", width = BASE_DIGITS));
        }
        f.pad_integral(true, "", &digits)
    }
}

impl Add for &BigUint {
    type Output = BigUint;

    fn add(self, other: &BigUint) -> BigUint {
        let length = self.limbs.len().max(other.limbs.len());
        let mut limbs = Vec::with_capacity(length + 1);
        let mut carry = 0;
        for i in 0..length {
            let limb = |number: &BigUint| number.limbs.get(i).map_or(0, |&limb| u64::from(limb));
            let sum = limb(self) + limb(other) + carry;
            limbs.push((sum % BASE) as u32);
            carry = sum / BASE;
        }
        limbs.push(carry as u32);
        BigUint::trimmed(limbs)
    }
}

impl Mul for &BigUint {
    type Output = BigUint;

    fn mul(self, other: &BigUint) -> BigUint {
        let mut limbs = vec![0u32; self.limbs.len() + other.limbs.len()];
        for (i, &a) in self.limbs.iter().enumerate() {
            let mut carry = 0;
            for (j, &b) in other.limbs.iter().enumerate() {
                let current = u64::from(limbs[i + j]) + u64::from(a) * u64::from(b) + carry;
                limbs[i + j] = (current % BASE) as u32;
                carry = current / BASE;
            }
            limbs[i + other.limbs.len()] = carry as u32;
        }
        BigUint::trimmed(limbs)
    }
}

impl Product for BigUint {
    fn product<I: Iterator<Item = BigUint>>(iter: I) -> BigUint {
        iter.fold(BigUint::from(1), |product, factor| &product * &factor)
    }
}

fn report(label: &str, number: &BigUint) {
    let text = number.to_string();
    let short = if text.len() > 40 { format!("{}...{}", &text[..18], &text[text.len() - 18..]) } else { text.clone() };
    println!("{label:<12} {:>4} digits, digit sum {:>4}: {short}", text.len(), number.digit_sum());
}

fn main() -> Result<(), String> {
    let a: BigUint = "123456789012345678901234567890".parse()?;
    let b: BigUint = "987654321098765432109876543210".parse()?;
    println!("a + b = {:>62}", &a + &b);
    println!("a * b = {:>62}", &a * &b);
    println!("30!   = {:>62}", BigUint::factorial(30));

    report("100!", &BigUint::factorial(100));
    report("450!", &BigUint::factorial(450));
    report("2^2000", &BigUint::from(2).pow(2000));
    report("a^20", &a.pow(20));

    let (mut previous, mut current) = (BigUint::from(0), BigUint::from(1));
    for _ in 1..1000 {
        let next = &previous + &current;
        previous = std::mem::replace(&mut current, next);
    }
    report("fib(1000)", &current);

    let square = (&a + &b).pow(2);
    let expanded = [&a * &a, &(&a * &b) * &BigUint::from(2), &b * &b].iter().fold(BigUint::from(0), |sum, x| &sum + x);
    println!("(a+b)^2 == a^2 + 2ab + b^2: {}", square == expanded);
    println!("7^300 * 7^200 == 7^500: {}", &BigUint::from(7).pow(300) * &BigUint::from(7).pow(200) == BigUint::from(7).pow(500));
    println!("\"12x4\": {}", "12x4".parse::<BigUint>().unwrap_err());
    Ok(())
}
