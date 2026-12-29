use std::fmt;
use std::ops::{Add, Mul};

const BASE: u64 = 1_000_000_000;

// Least significant block first. Zero has a single block.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Big(Vec<u64>);

impl Big {
    fn small(n: u64) -> Self {
        assert!(n < BASE);
        Self(vec![n])
    }

    fn pow(mut self, mut exponent: u32) -> Self {
        let mut result = Self::small(1);
        while exponent > 0 {
            if exponent & 1 == 1 {
                result = &result * &self;
            }
            exponent >>= 1;
            if exponent > 0 {
                self = &self * &self;
            }
        }
        result
    }
}

impl Add for &Big {
    type Output = Big;

    fn add(self, other: Self) -> Big {
        let mut blocks = Vec::new();
        let mut carry = 0;
        for i in 0..self.0.len().max(other.0.len()) {
            let sum = self.0.get(i).unwrap_or(&0) + other.0.get(i).unwrap_or(&0) + carry;
            blocks.push(sum % BASE);
            carry = sum / BASE;
        }
        if carry != 0 {
            blocks.push(carry);
        }
        Big(blocks)
    }
}

impl Mul for &Big {
    type Output = Big;

    fn mul(self, other: Self) -> Big {
        let mut blocks = vec![0; self.0.len() + other.0.len()];
        for (i, &x) in self.0.iter().enumerate() {
            let mut carry = 0;
            for (j, &y) in other.0.iter().enumerate() {
                let value = blocks[i + j] + x * y + carry;
                blocks[i + j] = value % BASE;
                carry = value / BASE;
            }
            blocks[i + other.0.len()] = carry;
        }
        while blocks.len() > 1 && blocks.last() == Some(&0) {
            blocks.pop();
        }
        Big(blocks)
    }
}

impl fmt::Display for Big {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (first, rest) = self.0.split_last().unwrap();
        write!(f, "{first}")?;
        for block in rest.iter().rev() {
            write!(f, "{block:09}")?;
        }
        Ok(())
    }
}

fn factorial(n: u64) -> Big {
    (2..=n).fold(Big::small(1), |p, i| &p * &Big::small(i))
}

fn main() {
    let a = factorial(150);
    let b = Big::small(2).pow(1000);
    let sum = &a + &b;
    let product = &a * &b;
    assert_eq!(&b + &b, Big::small(2).pow(1001));
    assert_eq!(&sum * &b, &product + &(&b * &b));
    for (name, value) in [
        ("150!", a),
        ("2^1000", b),
        ("Sum", sum),
        ("Product", product),
    ] {
        let digits = value.to_string();
        println!("{name} ({} digits)", digits.len());
        for line in digits.as_bytes().chunks(72) {
            println!("  {}", std::str::from_utf8(line).unwrap());
        }
    }
}
