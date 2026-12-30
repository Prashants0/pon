//! Signed big integers: parse, print, + - * / %, powers and greatest common divisor.
use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, Div, Mul, Neg, Rem, Sub};
use std::str::FromStr;

#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub struct BigInt { negative: bool, digits: Vec<u32> }
const BASE: u64 = 1_000_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseBigIntError { bad: Option<char> }
impl fmt::Display for ParseBigIntError { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { match self.bad { Some(c) => write!(f, "invalid digit {c:?}"), None => f.write_str("no digits") } } }
impl std::error::Error for ParseBigIntError {}

fn cmp(a: &[u32], b: &[u32]) -> Ordering { a.len().cmp(&b.len()).then_with(|| a.iter().rev().cmp(b.iter().rev())) }
fn trim(mut v: Vec<u32>) -> Vec<u32> { while let Some(0) = v.last() { v.pop(); } v }
fn add(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len().max(b.len()) + 1);
    let mut carry = 0u64;
    for i in 0..a.len().max(b.len()) {
        let s = carry + a.get(i).map_or(0, |&d| d as u64) + b.get(i).map_or(0, |&d| d as u64);
        out.push((s % BASE) as u32);
        carry = s / BASE;
    }
    if carry > 0 { out.push(carry as u32); }
    out
}
fn sub(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut borrow = 0i64;
    trim(a.iter().enumerate().map(|(i, &d)| {
        let mut s = i64::from(d) - borrow - b.get(i).copied().map_or(0, i64::from);
        borrow = if s < 0 { s += BASE as i64; 1 } else { 0 };
        s as u32
    }).collect())
}
fn mul(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = vec![0u32; a.len() + b.len()];
    for (i, &x) in a.iter().enumerate() {
        let mut carry = 0;
        for (j, &y) in b.iter().enumerate() {
            let s = x as u64 * y as u64 + out[i + j] as u64 + carry;
            out[i + j] = (s % BASE) as u32;
            carry = s / BASE;
        }
        out[i + b.len()] = carry as u32;
    }
    trim(out)
}
fn div_rem(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
    assert!(!b.is_empty(), "division by zero");
    let (mut quotient, mut rest) = (vec![0; a.len()], Vec::new());
    for (i, &d) in a.iter().enumerate().rev() {
        rest.insert(0, d);
        rest = trim(rest);
        let (mut lo, mut hi) = (0u64, BASE - 1);
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if cmp(&mul(b, &[mid as u32]), &rest) == Ordering::Greater { hi = mid - 1 } else { lo = mid }
        }
        quotient[i] = lo as u32;
        rest = sub(&rest, &mul(b, &[lo as u32]));
    }
    (trim(quotient), rest)
}

impl BigInt {
    fn new(negative: bool, digits: Vec<u32>) -> Self { let digits = trim(digits); BigInt { negative: negative && !digits.is_empty(), digits } }
    pub fn is_zero(&self) -> bool { self.digits.is_empty() }
    pub fn pow(&self, n: u32) -> BigInt { (0..n).fold(BigInt::from(1), |acc, _| &acc * self) }
    pub fn gcd(mut a: BigInt, mut b: BigInt) -> BigInt { while !b.is_zero() { (a, b) = (b.clone(), &a % &b); } BigInt { negative: false, ..a } }
    pub fn digit_sum(&self) -> u32 { self.to_string().bytes().filter(u8::is_ascii_digit).map(|b| u32::from(b - b'0')).sum() }
}
impl From<i64> for BigInt {
    fn from(n: i64) -> Self { let mut m = n.unsigned_abs(); let mut d = vec![]; while m > 0 { d.push((m % BASE) as u32); m /= BASE; } BigInt::new(n < 0, d) }
}
impl FromStr for BigInt {
    type Err = ParseBigIntError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (negative, text) = match s.strip_prefix('-') { Some(r) => (true, r), None => (false, s.strip_prefix('+').unwrap_or(s)) };
        if text.is_empty() { return Err(ParseBigIntError { bad: None }) }
        if let Some(c) = text.chars().find(|c| !c.is_ascii_digit()) { return Err(ParseBigIntError { bad: Some(c) }) }
        let digits = text.as_bytes().rchunks(9).map(|c| c.iter().fold(0, |n, b| n * 10 + u32::from(b - b'0'))).collect();
        Ok(BigInt::new(negative, digits))
    }
}
impl fmt::Display for BigInt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = self.digits.last().map_or_else(|| String::from("0"), u32::to_string);
        for d in self.digits.iter().rev().skip(1) { s += &format!("{d:09}"); }
        f.pad_integral(!self.negative, "", &s)
    }
}
impl PartialOrd for BigInt { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
impl Ord for BigInt {
    fn cmp(&self, o: &Self) -> Ordering {
        match (self.negative, o.negative) { (false, true) => Ordering::Greater, (true, false) => Ordering::Less, (false, false) => cmp(&self.digits, &o.digits), (true, true) => cmp(&o.digits, &self.digits) }
    }
}
impl<'a> Add<&'a BigInt> for &BigInt {
    type Output = BigInt;
    fn add(self, o: &'a BigInt) -> BigInt {
        if self.negative == o.negative { return BigInt::new(self.negative, add(&self.digits, &o.digits)) }
        match cmp(&self.digits, &o.digits) { Ordering::Less => BigInt::new(o.negative, sub(&o.digits, &self.digits)), _ => BigInt::new(self.negative, sub(&self.digits, &o.digits)) }
    }
}
impl Neg for BigInt { type Output = BigInt; fn neg(self) -> BigInt { BigInt::new(!self.negative, self.digits) } }
impl Sub for &BigInt { type Output = BigInt; fn sub(self, o: Self) -> BigInt { self + &-o.clone() } }
impl Mul for &BigInt { type Output = BigInt; fn mul(self, o: Self) -> BigInt { BigInt::new(self.negative ^ o.negative, mul(&self.digits, &o.digits)) } }
impl Div for &BigInt { type Output = BigInt; fn div(self, o: Self) -> BigInt { BigInt::new(self.negative != o.negative, div_rem(&self.digits, &o.digits).0) } }
impl Rem for &BigInt { type Output = BigInt; fn rem(self, o: Self) -> BigInt { BigInt::new(self.negative, div_rem(&self.digits, &o.digits).1) } }
macro_rules! forward { ($($t:ident $m:ident),*) => { $(impl $t for BigInt { type Output = BigInt; fn $m(self, o: BigInt) -> BigInt { (&self).$m(&o) } })* } }
forward!(Add add, Sub sub, Mul mul, Div div, Rem rem);
impl std::iter::Product for BigInt { fn product<I: Iterator<Item = Self>>(it: I) -> Self { it.fold(1.into(), |a, b| a * b) } }

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let f: BigInt = (1..=40i64).map(BigInt::from).product();
    println!("40! = {f}, digits sum to {}", f.digit_sum());
    let a: BigInt = "-123456789012345678901234567890".parse()?;
    let b: BigInt = "987654321".parse()?;
    println!("{}\n{}\n{}\n{}\n{}", &a + &b, &a - &b, &a * &b, &a / &b, &a % &b);
    println!("{}", &(&(&a / &b) * &b) + &(&a % &b) == a);
    println!("{}", BigInt::gcd(BigInt::from(2).pow(80) * BigInt::from(81), BigInt::from(6).pow(30)));
    println!("[{:>12}] [{:<+8}] [{:08}]", BigInt::from(-4200), BigInt::from(17), BigInt::from(-5));
    let (mut x, mut y) = (BigInt::from(0), BigInt::from(1));
    for _ in 0..150 { (x, y) = (y.clone(), x + y); }
    println!("fib(150) = {x}");
    let mut v: Vec<BigInt> = ["5", "-7", "10000000000", "0", "-70000000000", "+3"].iter().map(|s| s.parse()).collect::<Result<_, _>>()?;
    v.sort();
    println!("{}", v.iter().map(ToString::to_string).collect::<Vec<_>>().join(" < "));
    for bad in ["", "-", "12a4"] { println!("{:?} {}", bad, bad.parse::<BigInt>().unwrap_err()); }
    Ok(())
}
