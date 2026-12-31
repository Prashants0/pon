// Decimal numbers with a fixed number of places in the type, for money: exact sums, rounding modes, currency exchange.
use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Mul, Neg, Sub};
use std::str::FromStr;

/// A number with `P` decimal places, kept as a whole number of the smallest steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
struct Decimal<const P: u32>(i64);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Rounding {
    Down,
    HalfUp,
    HalfEven,
    Up,
}

#[derive(Debug, PartialEq)]
enum DecimalError {
    Empty,
    BadDigit(char),
    TooPrecise { places: usize, max: u32 },
    Overflow,
}

impl fmt::Display for DecimalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecimalError::Empty => f.write_str("empty"),
            DecimalError::BadDigit(c) => write!(f, "{c:?} is not a digit"),
            DecimalError::TooPrecise { places, max } => write!(f, "{places} places, at most {max}"),
            DecimalError::Overflow => f.write_str("too large"),
        }
    }
}

fn divide(n: i128, d: i128, mode: Rounding) -> i128 {
    let (q, r) = (n.div_euclid(d), n.rem_euclid(d));
    let up = match mode {
        Rounding::Down => false,
        Rounding::Up => r != 0,
        Rounding::HalfUp => 2 * r >= d,
        Rounding::HalfEven => 2 * r > d || (2 * r == d && q % 2 != 0),
    };
    q + i128::from(up)
}

impl<const P: u32> Decimal<P> {
    const SCALE: i64 = 10i64.pow(P);
    const ZERO: Self = Decimal(0);

    fn from_parts(whole: i64, fraction: i64) -> Self {
        Decimal(whole * Self::SCALE + fraction)
    }

    /// To another number of places.
    fn rescale<const Q: u32>(self, mode: Rounding) -> Decimal<Q> {
        if Q >= P {
            Decimal(self.0 * 10i64.pow(Q - P))
        } else {
            Decimal(divide(self.0 as i128, 10i128.pow(P - Q), mode) as i64)
        }
    }

    fn mul_rate<const R: u32>(self, rate: Decimal<R>, mode: Rounding) -> Self {
        Decimal(divide(self.0 as i128 * rate.0 as i128, Decimal::<R>::SCALE as i128, mode) as i64)
    }

    /// Splits into parts that add up exactly; the first ones get what is left over.
    fn split(self, parts: usize) -> Vec<Self> {
        let n = parts as i64;
        let (base, extra) = (self.0.div_euclid(n), self.0.rem_euclid(n));
        (0..n).map(|i| Decimal(base + i64::from(i < extra))).collect()
    }

    fn abs(self) -> Self {
        Decimal(self.0.abs())
    }
}

impl<const P: u32> FromStr for Decimal<P> {
    type Err = DecimalError;
    fn from_str(s: &str) -> Result<Self, DecimalError> {
        let s = s.trim().replace(['_', ','], "");
        let (negative, digits) = match s.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, s.as_str()),
        };
        if digits.is_empty() || digits == "." {
            return Err(DecimalError::Empty);
        }
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
        if fraction.len() > P as usize {
            return Err(DecimalError::TooPrecise { places: fraction.len(), max: P });
        }
        let mut value: i64 = 0;
        for c in whole.chars().chain(fraction.chars()).chain(std::iter::repeat_n('0', P as usize - fraction.len())) {
            let digit = c.to_digit(10).ok_or(DecimalError::BadDigit(c))? as i64;
            value = value.checked_mul(10).and_then(|v| v.checked_add(digit)).ok_or(DecimalError::Overflow)?;
        }
        Ok(Decimal(if negative { -value } else { value }))
    }
}

impl<const P: u32> fmt::Display for Decimal<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let whole = (self.0.abs() / Self::SCALE).to_string();
        let mut text = String::new();
        for (i, c) in whole.chars().enumerate() {
            if f.alternate() && i > 0 && (whole.len() - i) % 3 == 0 {
                text.push(',');
            }
            text.push(c);
        }
        if P > 0 {
            text += &format!(".{:0width$}", self.0.abs() % Self::SCALE, width = P as usize);
        }
        f.pad_integral(self.0 >= 0, "", &text)
    }
}

impl<const P: u32> Add for Decimal<P> {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Decimal(self.0 + o.0)
    }
}
impl<const P: u32> Sub for Decimal<P> {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Decimal(self.0 - o.0)
    }
}
impl<const P: u32> Neg for Decimal<P> {
    type Output = Self;
    fn neg(self) -> Self {
        Decimal(-self.0)
    }
}
impl<const P: u32> AddAssign for Decimal<P> {
    fn add_assign(&mut self, o: Self) {
        self.0 += o.0;
    }
}
impl<const P: u32> Mul<i64> for Decimal<P> {
    type Output = Self;
    fn mul(self, n: i64) -> Self {
        Decimal(self.0 * n)
    }
}
impl<const P: u32> Sum for Decimal<P> {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::ZERO, Add::add)
    }
}
impl<'a, const P: u32> Sum<&'a Decimal<P>> for Decimal<P> {
    fn sum<I: Iterator<Item = &'a Self>>(iter: I) -> Self {
        iter.copied().sum()
    }
}

type Money = Decimal<2>;
type Rate = Decimal<6>;

struct Exchange {
    rates: Vec<(&'static str, Rate)>,
    fee: Rate,
}

impl Exchange {
    /// The rates say how much of the base currency one unit is worth.
    fn convert(&self, amount: Money, from: &str, to: &str) -> Result<(Money, Money), String> {
        let rate = |code: &str| self.rates.iter().find(|(c, _)| *c == code).map(|(_, r)| *r).ok_or_else(|| format!("no rate for {code}"));
        let (from_rate, to_rate) = (rate(from)?, rate(to)?);
        let in_base: Decimal<6> = amount.rescale::<6>(Rounding::HalfEven).mul_rate(from_rate, Rounding::HalfEven);
        let raw = Decimal::<6>(divide(in_base.0 as i128 * Rate::SCALE as i128, to_rate.0 as i128, Rounding::HalfEven) as i64);
        let gross: Money = raw.rescale(Rounding::HalfEven);
        let fee = gross.mul_rate(self.fee, Rounding::Up);
        Ok((gross - fee, fee))
    }
}

fn main() {
    let prices: Vec<Money> = ["19.99", "0.01", "1,250.5", "3", "-4.75", "0.10", "0.20"].iter().map(|s| s.parse().unwrap()).collect();
    let total: Money = prices.iter().sum();
    println!("total {total} of {}", prices.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(" + "));
    println!("as floats 0.1 + 0.2 = {}, as decimals {}", 0.1 + 0.2, prices[5] + prices[6]);
    println!("[{:>12}] [{:<12}] [{:+}] [{:012}] [{:#}] [{:+#015}]", total, total, total, total, Money::from_parts(1234567, 89), Money::from_parts(-1234567, -89));
    let bill: Money = "100.00".parse().unwrap();
    for parts in [3, 7, 1] {
        let shares = bill.split(parts);
        let sum: Money = shares.iter().sum();
        println!("{bill} in {parts}: {} (sum {sum})", shares.iter().map(ToString::to_string).collect::<Vec<_>>().join(" "));
    }
    println!("{:?}", (-bill).split(3).iter().map(|d| d.0).collect::<Vec<_>>());
    let vat: Rate = "0.19".parse().unwrap();
    for amount in ["0.05", "0.25", "1.50", "2.50", "-2.50", "99.99"] {
        let net: Money = amount.parse().unwrap();
        let taxes: Vec<String> = [Rounding::Down, Rounding::HalfUp, Rounding::HalfEven, Rounding::Up].iter().map(|&m| net.mul_rate(vat, m).to_string()).collect();
        let tenth: Vec<String> = [Rounding::Down, Rounding::HalfUp, Rounding::HalfEven, Rounding::Up].iter().map(|&m| net.rescale::<1>(m).to_string()).collect();
        println!("{net:>7}: tax {} | to one place {}", taxes.join(" "), tenth.join(" "));
    }
    let exchange = Exchange { rates: vec![("EUR", "1".parse().unwrap()), ("USD", "0.921659".parse().unwrap()), ("JPY", "0.006112".parse().unwrap()), ("CHF", "1.0432".parse().unwrap())], fee: "0.0125".parse().unwrap() };
    let amount: Money = "250.00".parse().unwrap();
    for (from, to) in [("EUR", "USD"), ("USD", "EUR"), ("USD", "JPY"), ("JPY", "CHF"), ("CHF", "CHF"), ("EUR", "GBP")] {
        match exchange.convert(amount, from, to) {
            Ok((net, fee)) => println!("{amount:#} {from} -> {net:#} {to} (fee {fee})"),
            Err(e) => println!("{amount} {from} -> {to}: {e}"),
        }
    }
    let there = exchange.convert(amount, "EUR", "USD").unwrap().0;
    let back = exchange.convert(there, "USD", "EUR").unwrap().0;
    println!("there and back: {back}, lost {}", (amount - back).abs());
    for text in ["", "-", "1.234", "12a.5", "9999999999999999999", ".5", "5.", "-0.07", "1_000"] {
        println!("{text:?} -> {:?}", text.parse::<Money>().map(|m| m.to_string()).map_err(|e| e.to_string()));
    }
    let whole: Decimal<0> = "42".parse().unwrap();
    let fine: Decimal<4> = Money::from_parts(3, 14).rescale(Rounding::Down);
    println!("{whole} {} {fine} {} {}", whole * 2, Decimal::<4>::SCALE, Decimal::<3>(-1).rescale::<0>(Rounding::HalfUp));
}
