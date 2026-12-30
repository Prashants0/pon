use std::cmp::Ordering;
use std::fmt;
use std::iter::{Product, Sum};
use std::ops::{Add, AddAssign, Div, Mul, Rem, Sub, ShlAssign};
use std::str::FromStr;

#[derive(Clone, PartialEq, Eq, Default, Hash)]
struct Big { limbs: Vec<u32> }
const BASE: u64 = 1 << 32;
impl Big {
    #[allow(non_snake_case)] fn ZERO() -> Big { Big { limbs: Vec::new() } }
    fn trim(mut self) -> Big { while self.limbs.pop_if(|l| *l == 0).is_some() {} self }
    fn is_zero(&self) -> bool { self.limbs.is_empty() }
    fn div_small(&self, d: u32) -> (Big, u32) {
        let mut rest = 0u64;
        let mut limbs: Vec<u32> = self.limbs.iter().rev().map(|&l| { let n = rest << 32 | l as u64; rest = n % d as u64; (n / d as u64) as u32 }).collect();
        limbs.reverse();
        (Big { limbs }.trim(), rest as u32)
    }
    fn bits(&self) -> usize { self.limbs.last().map_or(0, |l| self.limbs.len() * 32 - l.leading_zeros() as usize) }
    fn bit(&self, i: usize) -> bool { self.limbs.get(i / 32).is_some_and(|l| l >> (i % 32) & 1 == 1) }
    fn div_rem(&self, d: &Big) -> Option<(Big, Big)> {
        if d.is_zero() { return None }
        if let [one] = d.limbs[..] { let (q, r) = self.div_small(one); return Some((q, r.into())) }
        let (mut q, mut r) = (Big { limbs: vec![0; self.limbs.len()] }, Big::ZERO());
        for i in (0..self.bits()).rev() { r <<= 1; if self.bit(i) { r += &Big::from(1) } if r >= *d { r = &r - d; q.limbs[i / 32] |= 1 << (i % 32) } }
        Some((q.trim(), r))
    }
    fn pow(&self, n: u32) -> Big { (0..32 - n.leading_zeros()).rev().fold(Big::from(1), |a, i| { let a = &a * &a; if n >> i & 1 == 1 { &a * self } else { a } }) }
    fn mod_pow(&self, mut e: Big, m: &Big) -> Big { let (mut b, mut out) = (self % m, Big::from(1)); while !e.is_zero() { if e.bit(0) { out = &(&out * &b) % m } b = &(&b * &b) % m; e = e.div_small(2).0 } out }
    fn sqrt(&self) -> Big { let mut x = Big::from(1); x <<= self.bits() as u32 / 2 + 1; loop { let y = (&x + &(self / &x)).div_small(2).0; if y >= x { return x } x = y } }
}
impl From<u32> for Big { fn from(n: u32) -> Big { Big { limbs: vec![n] }.trim() } }
impl From<i32> for Big { fn from(n: i32) -> Big { Big::from(n.unsigned_abs()) } }
impl From<u128> for Big { fn from(n: u128) -> Big { Big { limbs: (0..4).map(|i| (n >> (32 * i)) as u32).collect() }.trim() } }
impl TryFrom<&Big> for u64 { type Error = &'static str; fn try_from(b: &Big) -> Result<u64, Self::Error> { match b.limbs[..] { [] => Ok(0), [a] => Ok(a.into()), [a, b] => Ok((b as u64) << 32 | a as u64), _ => Err("too large for u64") } } }
impl Ord for Big { fn cmp(&self, o: &Big) -> Ordering { self.limbs.len().cmp(&o.limbs.len()).then_with(|| self.limbs.iter().rev().cmp(o.limbs.iter().rev())) } }
impl PartialOrd for Big { fn partial_cmp(&self, o: &Big) -> Option<Ordering> { Some(self.cmp(o)) } }
impl AddAssign<&Big> for Big {
    fn add_assign(&mut self, o: &Big) {
        if self.limbs.len() < o.limbs.len() { self.limbs.resize(o.limbs.len(), 0) }
        let mut carry = false;
        for (i, a) in self.limbs.iter_mut().enumerate() { let (x, c) = a.overflowing_add(o.limbs.get(i).copied().unwrap_or_default()); let (x, d) = x.overflowing_add(carry as u32); *a = x; carry = c | d; }
        if carry { self.limbs.push(1) }
    }
}
impl ShlAssign<u32> for Big { fn shl_assign(&mut self, n: u32) { let (words, bits) = (n as usize / 32, n % 32); if bits > 0 { let mut carry = 0; for l in &mut self.limbs { (*l, carry) = (*l << bits | carry, *l >> (32 - bits)); } if carry > 0 { self.limbs.push(carry) } } if !self.is_zero() { self.limbs.splice(..0, std::iter::repeat(0).take(words)); } } }
impl Add for &Big { type Output = Big; fn add(self, o: &Big) -> Big { let mut a = self.clone(); a += o; a } }
impl Sub for &Big { type Output = Big; fn sub(self, o: &Big) -> Big { assert!(*self >= *o, "{self} - {o} is negative"); let mut borrow = 0i64; Big { limbs: self.limbs.iter().enumerate().map(|(i, &a)| { let d = a as i64 - borrow - o.limbs.get(i).map_or(0, |&b| i64::from(b)); borrow = (d < 0) as i64; d.rem_euclid(BASE as i64) as u32 }).collect() }.trim() } }
impl Mul for &Big { type Output = Big; fn mul(self, o: &Big) -> Big { let mut out = vec![0u32; self.limbs.len() + o.limbs.len()]; for (i, &a) in self.limbs.iter().enumerate() { let mut carry = 0u64; for (j, &b) in o.limbs.iter().enumerate() { let t = a as u64 * b as u64 + out[i + j] as u64 + carry; out[i + j] = t as u32; carry = t >> 32; } out[i + o.limbs.len()] = carry as u32; } Big { limbs: out }.trim() } }
macro_rules! divide { ($($tr:ident $f:ident $i:tt),*) => { $(impl $tr for &Big { type Output = Big; fn $f(self, o: &Big) -> Big { self.div_rem(o).expect("division by zero").$i } })* } }
divide!(Div div 0, Rem rem 1);
impl Sum for Big { fn sum<I: Iterator<Item = Big>>(it: I) -> Big { it.fold(Big::ZERO(), |mut a, b| { a += &b; a }) } }
impl<'a> Product<&'a Big> for Big { fn product<I: Iterator<Item = &'a Big>>(it: I) -> Big { it.fold(1.into(), |a, b| &a * b) } }
impl fmt::Display for Big { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { let (mut parts, mut n) = (vec![], self.clone()); while !n.is_zero() { let (q, r) = n.div_small(1_000_000_000); parts.push(r); n = q } let mut s = parts.pop().unwrap_or(0).to_string(); for p in parts.iter().rev() { s += &format!("{p:09}") } f.pad_integral(true, "", &s) } }
impl fmt::LowerHex for Big { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { let mut it = self.limbs.iter().rev(); let mut s = it.next().map_or("0".into(), |l| format!("{l:x}")); it.for_each(|l| s.push_str(&format!("{l:08x}"))); f.pad_integral(true, "0x", &s) } }
impl fmt::Debug for Big { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.debug_tuple("Big").field(&format_args!("{self}")).finish() } }
impl FromStr for Big { type Err = String; fn from_str(s: &str) -> Result<Big, String> { if s.is_empty() { return Err("no digits".into()) } let ten = Big::from(10); s.bytes().filter(|&b| b != b'_').enumerate().try_fold(Big::ZERO(), |n, (i, b)| match b { b'0'..=b'9' => Ok(&(&n * &ten) + &Big::from(u32::from(b - b'0'))), _ => Err(format!("{:?} at {i}", char::from(b))) }) } }

fn main() -> Result<(), String> {
    let f: Big = (1..=30u32).map(Big::from).collect::<Vec<_>>().iter().product();
    println!("30! = {f}\n{f:#x} {} bits", f.bits());
    let (a, b): (Big, Big) = ("123_456_789_012_345_678_901_234_567_890".parse()?, "987654321098765432109876543210".parse()?);
    println!("{}\n{}\n{}", &a + &b, &b - &a, &a * &b);
    let (q, r) = (&a * &a).div_rem(&b).unwrap(); println!("{q} {r} {}", &(&q * &b) + &r == &a * &a);
    println!("{} {:?}", Big::from(2).pow(200), a.cmp(&b)); println!("{:>12}|{:<6}|{:012}|{:?}", Big::from(12345), Big::from(7), Big::from(99), Big::ZERO());
    let p: Big = "170141183460469231731687303715884105727".parse()?; println!("{} {}", Big::from(3).mod_pow(&p - &Big::from(1), &p), p == Big::from(u128::MAX >> 1));
    println!("{} {}", Big::from(2).pow(129).sqrt(), Big::from(10u32.pow(9)).pow(6).sqrt());
    println!("{:?} {:?} {:?}", "12x".parse::<Big>(), "".parse::<Big>(), a.div_rem(&Big::ZERO())); println!("{:?} {:?}", u64::try_from(&Big::from(1u128 << 63)), u64::try_from(&a));
    println!("{}", (0..100u32).map(|i| Big::from(i).pow(20)).sum::<Big>()); let mut v = vec![b, a.clone(), f, a]; v.sort(); v.dedup(); println!("{:?}", v.iter().map(Big::bits).collect::<Vec<_>>());
    let (mut x, mut y) = (Big::from(0), Big::from(1)); for _ in 0..300 { let z = &x + &y; x = std::mem::replace(&mut y, z); } println!("{x}");
    let digits = Big::from(7).pow(300).to_string(); println!("{} {:?}", digits.len(), digits.bytes().fold([0; 10], |mut a, b| { a[usize::from(b - b'0')] += 1; a })); Ok(())
}
