//! Money as fixed-point cents: invoices with discounts, tax groups, rounding rules and aligned printing.
use std::collections::BTreeMap;
use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Mul, Neg, Sub};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash)]
struct Money(i64);

#[derive(Debug, PartialEq, Eq)]
enum MoneyError {
    Format(String),
    Overflow,
}

impl fmt::Display for MoneyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MoneyError::Format(s) => write!(f, "{s:?} is not an amount of money"),
            MoneyError::Overflow => f.write_str("amount is too large"),
        }
    }
}

impl Money {
    const ZERO: Money = Money(0);

    fn cents(self) -> i64 {
        self.0
    }

    fn parse(text: &str) -> Result<Money, MoneyError> {
        let bad = || MoneyError::Format(text.to_string());
        let trimmed = text.trim();
        let (negative, digits) = match trimmed.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, trimmed),
        };
        let (whole, cents) = digits.split_once('.').unwrap_or((digits, "00"));
        if whole.is_empty() || cents.len() != 2 || !whole.bytes().chain(cents.bytes()).all(|b| b.is_ascii_digit() || b == b'_') {
            return Err(bad());
        }
        let whole: i64 = whole.replace('_', "").parse().map_err(|_| MoneyError::Overflow)?;
        let cents: i64 = cents.parse().map_err(|_| bad())?;
        let total = whole.checked_mul(100).and_then(|w| w.checked_add(cents)).ok_or(MoneyError::Overflow)?;
        Ok(Money(if negative { -total } else { total }))
    }

    /// `self * numerator / denominator`, rounded half away from zero.
    fn scale(self, numerator: i64, denominator: i64) -> Money {
        let product = self.0 as i128 * numerator as i128;
        let denominator = denominator as i128;
        let half = denominator / 2;
        let rounded = if product >= 0 { (product + half) / denominator } else { (product - half) / denominator };
        Money(rounded as i64)
    }

    /// Banker's rounding: halves go to the even cent.
    fn scale_even(self, numerator: i64, denominator: i64) -> Money {
        let product = self.0 as i128 * numerator as i128;
        let denominator = denominator as i128;
        let (quotient, remainder) = (product.div_euclid(denominator), product.rem_euclid(denominator));
        let up = match (remainder * 2).cmp(&denominator) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Equal => quotient % 2 != 0,
            std::cmp::Ordering::Less => false,
        };
        Money((quotient + up as i128) as i64)
    }

    /// Splits into `parts` amounts that differ by at most one cent and add up exactly.
    fn split(self, parts: u32) -> Vec<Money> {
        let parts = parts as i64;
        let base = self.0.div_euclid(parts);
        let extra = self.0.rem_euclid(parts);
        (0..parts).map(|i| Money(base + (i < extra) as i64)).collect()
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let whole = (self.0.abs() / 100).to_string();
        let mut grouped = String::new();
        for (i, digit) in whole.chars().enumerate() {
            if i > 0 && (whole.len() - i) % 3 == 0 {
                grouped.push(',');
            }
            grouped.push(digit);
        }
        let text = format!("{}{grouped}.{:02}", if self.0 < 0 { "-" } else { "" }, self.0.abs() % 100);
        f.pad_integral(true, "", &text)
    }
}

impl Add for Money {
    type Output = Money;
    fn add(self, other: Money) -> Money {
        Money(self.0 + other.0)
    }
}
impl Sub for Money {
    type Output = Money;
    fn sub(self, other: Money) -> Money {
        Money(self.0 - other.0)
    }
}
impl Neg for Money {
    type Output = Money;
    fn neg(self) -> Money {
        Money(-self.0)
    }
}
impl Mul<u32> for Money {
    type Output = Money;
    fn mul(self, quantity: u32) -> Money {
        Money(self.0 * i64::from(quantity))
    }
}
impl AddAssign for Money {
    fn add_assign(&mut self, other: Money) {
        self.0 += other.0;
    }
}
impl Sum for Money {
    fn sum<I: Iterator<Item = Money>>(iter: I) -> Money {
        iter.fold(Money::ZERO, |a, b| a + b)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum TaxClass {
    Standard,
    Reduced,
    Exempt,
}

impl TaxClass {
    /// Rate in tenths of a percent.
    fn per_mille(self) -> i64 {
        match self {
            TaxClass::Standard => 190,
            TaxClass::Reduced => 70,
            TaxClass::Exempt => 0,
        }
    }
}

#[derive(Debug, Clone)]
enum Discount {
    None,
    Percent(u8),
    Amount(Money),
    /// Buy `buy`, pay for `pay`.
    Bundle { buy: u32, pay: u32 },
}

#[derive(Debug, Clone)]
struct Line {
    description: &'static str,
    quantity: u32,
    unit_price: Money,
    tax: TaxClass,
    discount: Discount,
}

impl Line {
    fn gross(&self) -> Money {
        self.unit_price * self.quantity
    }

    fn discount_amount(&self) -> Money {
        match self.discount {
            Discount::None => Money::ZERO,
            Discount::Percent(p) => self.gross().scale(p.into(), 100),
            Discount::Amount(amount) => amount.min(self.gross()),
            Discount::Bundle { buy, pay } => self.unit_price * (self.quantity / buy * (buy - pay)),
        }
    }

    fn net(&self) -> Money {
        self.gross() - self.discount_amount()
    }
}

struct Invoice {
    number: String,
    lines: Vec<Line>,
    shipping: Money,
}

impl Invoice {
    fn tax_groups(&self) -> BTreeMap<TaxClass, (Money, Money)> {
        let mut groups: BTreeMap<TaxClass, (Money, Money)> = BTreeMap::new();
        for line in &self.lines {
            groups.entry(line.tax).or_default().0 += line.net();
        }
        groups.entry(TaxClass::Standard).or_default().0 += self.shipping;
        for (class, (net, tax)) in groups.iter_mut() {
            *tax = net.scale(class.per_mille(), 1000);
        }
        groups
    }

    fn total(&self) -> Money {
        self.tax_groups().values().map(|&(net, tax)| net + tax).sum()
    }

    fn print(&self) {
        println!("Invoice {}", self.number);
        println!("{:<24}{:>4} {:>10} {:>10} {:>11}", "item", "qty", "price", "discount", "net");
        for line in &self.lines {
            let discount = line.discount_amount();
            let shown = if discount == Money::ZERO { String::new() } else { format!("{}", -discount) };
            println!("{:<24}{:>4} {:>10} {:>10} {:>11}", line.description, line.quantity, line.unit_price, shown, line.net());
        }
        println!("{:<24}{:>4} {:>10} {:>10} {:>11}", "shipping", "", "", "", self.shipping);
        println!("{}", "-".repeat(63));
        for (class, (net, tax)) in self.tax_groups() {
            let rate = class.per_mille();
            println!("{:>40} {:>10} {:>11}", format!("{class:?} {}.{}% on", rate / 10, rate % 10), net, tax);
        }
        println!("{:>51} {:>11}", "total", self.total());
    }
}

fn main() {
    let money = |s: &str| Money::parse(s).unwrap();
    let invoice = Invoice {
        number: "2026-0042".to_string(),
        lines: vec![
            Line { description: "Notebook A5", quantity: 12, unit_price: money("3.49"), tax: TaxClass::Standard, discount: Discount::Bundle { buy: 4, pay: 3 } },
            Line { description: "Fountain pen", quantity: 1, unit_price: money("129.00"), tax: TaxClass::Standard, discount: Discount::Percent(15) },
            Line { description: "Novel (paperback)", quantity: 3, unit_price: money("11.99"), tax: TaxClass::Reduced, discount: Discount::None },
            Line { description: "Gift card", quantity: 2, unit_price: money("25.00"), tax: TaxClass::Exempt, discount: Discount::None },
            Line { description: "Ink, 50 ml", quantity: 2, unit_price: money("7.25"), tax: TaxClass::Standard, discount: Discount::Amount(money("20.00")) },
            Line { description: "Server rack", quantity: 3, unit_price: money("1_234_567.89"), tax: TaxClass::Standard, discount: Discount::Percent(3) },
        ],
        shipping: money("4.90"),
    };
    invoice.print();
    let total = invoice.total();
    let shares = total.split(7);
    println!("split in 7: {} ... {} (sum {})", shares[0], shares[6], shares.iter().copied().sum::<Money>());
    assert_eq!(shares.iter().copied().sum::<Money>(), total);
    println!("refund split in 3: {:?}", money("-0.10").split(3).iter().map(|m| m.cents()).collect::<Vec<_>>());

    println!("rounding of half cents (half up / half even):");
    for cents in [5, 15, 25, 35, -5, -15, 1005] {
        let m = Money(cents);
        println!("  {:>7} / 10 -> {:>6} / {:>6}", m, m.scale(1, 10), m.scale_even(1, 10));
    }
    for (text, width) in [("0.00", 8), ("-0.05", 8), ("1234.50", 12), ("-9876543.21", 16), ("7", 4)] {
        let m = money(text);
        println!("[{m:>width$}] [{m:<width$}] [{m:+}] [{m:0width$}]");
    }
    for bad in ["", "12.5", "1.234", "abc", "-", "12,50", "99999999999999999999.00", "92233720368547758.08", " 5.00 "] {
        match Money::parse(bad) {
            Ok(m) => println!("{bad:?} -> {m}"),
            Err(e) => println!("{bad:?} -> {e}"),
        }
    }
    let prices = ["19.99", "5.01", "0.99", "120.00", "5.01"].map(money);
    let mut sorted = prices;
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    println!("highest first: {}", sorted.map(|m| m.to_string()).join(" "));
    println!("max {} min {} sum {}", prices.iter().max().unwrap(), prices.iter().min().unwrap(), prices.into_iter().sum::<Money>());
    let huge = Money(i64::MAX) + Money(1);
    println!("not reached: {huge}");
}
