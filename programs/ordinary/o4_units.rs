// Quantities with units checked by the type system, conversions and a small parser for "12.5 km".
use std::fmt;
use std::marker::PhantomData;
use std::ops::{Add, Div, Mul, Sub};
use std::str::FromStr;

trait Unit: Copy + PartialEq {
    const SYMBOL: &'static str;
    const NAME: &'static str;
    /// How many base units one of these is.
    const FACTOR: f64;
    type Dimension: Dimension;
}

trait Dimension {
    const BASE: &'static str;
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Length;
#[derive(Clone, Copy, Debug, PartialEq)]
struct Time;
#[derive(Clone, Copy, Debug, PartialEq)]
struct Mass;

impl Dimension for Length {
    const BASE: &'static str = "m";
}
impl Dimension for Time {
    const BASE: &'static str = "s";
}
impl Dimension for Mass {
    const BASE: &'static str = "kg";
}

macro_rules! unit {
    ($name:ident, $symbol:literal, $long:literal, $factor:expr, $dim:ty) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        struct $name;
        impl Unit for $name {
            const SYMBOL: &'static str = $symbol;
            const NAME: &'static str = $long;
            const FACTOR: f64 = $factor;
            type Dimension = $dim;
        }
    };
}

unit!(Meter, "m", "meter", 1.0, Length);
unit!(Kilometer, "km", "kilometer", 1000.0, Length);
unit!(Mile, "mi", "mile", 1609.344, Length);
unit!(Foot, "ft", "foot", 0.3048, Length);
unit!(Second, "s", "second", 1.0, Time);
unit!(Minute, "min", "minute", 60.0, Time);
unit!(Hour, "h", "hour", 3600.0, Time);
unit!(Kilogram, "kg", "kilogram", 1.0, Mass);
unit!(Pound, "lb", "pound", 0.45359237, Mass);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Quantity<U: Unit> {
    value: f64,
    unit: PhantomData<U>,
}

impl<U: Unit> Quantity<U> {
    fn new(value: f64) -> Self {
        Quantity { value, unit: PhantomData }
    }
    fn to<V>(self) -> Quantity<V>
    where
        V: Unit<Dimension = U::Dimension>,
    {
        Quantity::new(self.value * U::FACTOR / V::FACTOR)
    }
    fn base(self) -> f64 {
        self.value * U::FACTOR
    }
}

impl<U: Unit> Add for Quantity<U> {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Quantity::new(self.value + rhs.value)
    }
}
impl<U: Unit> Sub for Quantity<U> {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Quantity::new(self.value - rhs.value)
    }
}
impl<U: Unit> Mul<f64> for Quantity<U> {
    type Output = Self;
    fn mul(self, rhs: f64) -> Self {
        Quantity::new(self.value * rhs)
    }
}
impl<U: Unit> PartialOrd for Quantity<U> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.value.partial_cmp(&other.value)
    }
}
impl<U: Unit> std::iter::Sum for Quantity<U> {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Quantity::new(0.0), |a, b| a + b)
    }
}

impl<U: Unit> fmt::Display for Quantity<U> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let precision = f.precision().unwrap_or(2);
        let text = format!("{:.*} {}", precision, self.value, U::SYMBOL);
        match (f.width(), f.align()) {
            (None, _) => f.write_str(&text),
            (Some(w), Some(fmt::Alignment::Left)) => write!(f, "{text:<w$}"),
            (Some(w), Some(fmt::Alignment::Center)) => write!(f, "{text:^w$}"),
            (Some(w), _) => write!(f, "{text:>w$}"),
        }
    }
}

/// A speed is a length per time; the result unit is described, not typed.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Speed<L: Unit, T: Unit> {
    value: f64,
    units: PhantomData<(L, T)>,
}

impl<L, T> Div<Quantity<T>> for Quantity<L>
where
    L: Unit<Dimension = Length>,
    T: Unit<Dimension = Time>,
{
    type Output = Speed<L, T>;
    fn div(self, rhs: Quantity<T>) -> Speed<L, T> {
        Speed { value: self.value / rhs.value, units: PhantomData }
    }
}

impl<L: Unit, T: Unit> Speed<L, T> {
    fn to<L2: Unit<Dimension = L::Dimension>, T2: Unit<Dimension = T::Dimension>>(self) -> Speed<L2, T2> {
        Speed { value: self.value * (L::FACTOR / L2::FACTOR) / (T::FACTOR / T2::FACTOR), units: PhantomData }
    }
}

impl<L: Unit, T: Unit> fmt::Display for Speed<L, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.2} {}/{}", self.value, L::SYMBOL, T::SYMBOL)
    }
}

#[derive(Debug, PartialEq)]
enum ParseError {
    NoUnit,
    BadNumber(String),
    WrongUnit { expected: &'static str, found: String },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::NoUnit => f.write_str("a unit is missing"),
            ParseError::BadNumber(s) => write!(f, "`{s}` is not a number"),
            ParseError::WrongUnit { expected, found } => write!(f, "expected the unit `{expected}`, found `{found}`"),
        }
    }
}

impl<U: Unit> FromStr for Quantity<U> {
    type Err = ParseError;
    fn from_str(s: &str) -> Result<Self, ParseError> {
        let s = s.trim();
        let split = s.find(|c: char| c.is_alphabetic()).ok_or(ParseError::NoUnit)?;
        let (number, unit) = s.split_at(split);
        let value: f64 = number.trim().parse().map_err(|_| ParseError::BadNumber(number.trim().to_string()))?;
        if unit != U::SYMBOL {
            return Err(ParseError::WrongUnit { expected: U::SYMBOL, found: unit.to_string() });
        }
        Ok(Quantity::new(value))
    }
}

fn describe<U: Unit>() -> String {
    format!("{} ({}) = {} {}", U::NAME, U::SYMBOL, U::FACTOR, <U::Dimension as Dimension>::BASE)
}

fn total_in<U, V>(parts: &[Quantity<U>]) -> Quantity<V>
where
    U: Unit,
    V: Unit<Dimension = U::Dimension>,
{
    parts.iter().copied().sum::<Quantity<U>>().to()
}

fn main() {
    println!("{}", describe::<Mile>());
    println!("{}", describe::<Pound>());
    println!("{}", describe::<Minute>());

    let marathon: Quantity<Kilometer> = Quantity::new(42.195);
    let in_miles: Quantity<Mile> = marathon.to();
    let in_feet = marathon.to::<Foot>();
    println!("marathon: {marathon} = {in_miles:.3} = {in_feet:.0}");
    println!("[{:>14}] [{:<14.1}] [{:^14.4}]", marathon, in_miles, marathon.to::<Meter>());

    let time: Quantity<Hour> = Quantity::new(2.0) + Quantity::<Minute>::new(1.0).to() + Quantity::<Second>::new(9.0).to();
    println!("record time: {time:.4} = {:.1}", time.to::<Minute>());
    let speed = marathon / time;
    let mph: Speed<Mile, Hour> = speed.to();
    let mps = speed.to::<Meter, Second>();
    println!("speed: {speed} = {mph} = {mps}");

    let legs = [Quantity::<Mile>::new(3.1), Quantity::new(6.2), Quantity::new(13.1), Quantity::new(0.5)];
    let total: Quantity<Kilometer> = total_in(&legs);
    println!("legs total: {total:.2}; longest {}", legs.iter().copied().fold(legs[0], |a, b| if b > a { b } else { a }));
    println!("difference to marathon: {:.3}", marathon - total);

    let bag = Quantity::<Pound>::new(50.0);
    let limit = Quantity::<Kilogram>::new(23.0);
    let over = bag.to::<Kilogram>() - limit;
    println!("bag {bag} is {:.2}; limit {limit}; over by {over:.3}: {}", bag.to::<Kilogram>(), bag.to::<Kilogram>() > limit);
    println!("three bags: {} ({} kg in base units)", bag * 3.0, (bag * 3.0).base());

    let inputs = ["12.5 km", "  3mi", "7", "x km", "5 m", "1e3 km", "-0.25km"];
    for input in inputs {
        match input.parse::<Quantity<Kilometer>>() {
            Ok(q) => println!("{input:>9} -> {q} = {:.1}", q.to::<Meter>()),
            Err(e) => println!("{input:>9} -> error: {e}"),
        }
    }
    let parsed: Result<Vec<Quantity<Minute>>, _> = "5min 10min 0.5min".split(' ').map(str::parse).collect();
    match parsed {
        Ok(list) => println!("sum of minutes: {}", list.into_iter().sum::<Quantity<Minute>>().to::<Second>()),
        Err(e) => println!("error: {e}"),
    }
}
