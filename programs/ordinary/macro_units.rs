//! Units of measure with a macro that writes a newtype and its operators for each of them.
use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub};

macro_rules! unit {
    ($(#[$meta:meta])* $name:ident, $symbol:literal) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
        pub struct $name(pub f64);

        impl $name {
            pub const SYMBOL: &'static str = $symbol;
            pub const ZERO: Self = $name(0.0);

            pub fn new(value: f64) -> Self {
                Self(value)
            }
            pub fn value(self) -> f64 {
                self.0
            }
            pub fn abs(self) -> Self {
                Self(self.0.abs())
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                if let Some(p) = f.precision() {
                    write!(f, "{:.*} {}", p, self.0, Self::SYMBOL)
                } else {
                    write!(f, "{} {}", self.0, $symbol)
                }
            }
        }

        impl_op!(Add, add, $name, +);
        impl_op!(Sub, sub, $name, -);

        impl AddAssign for $name {
            fn add_assign(&mut self, other: Self) {
                self.0 += other.0;
            }
        }
        impl Neg for $name {
            type Output = Self;
            fn neg(self) -> Self {
                Self(-self.0)
            }
        }
        impl Mul<f64> for $name {
            type Output = Self;
            fn mul(self, k: f64) -> Self {
                Self(self.0 * k)
            }
        }
        impl Mul<$name> for f64 {
            type Output = $name;
            fn mul(self, k: $name) -> $name {
                $name(self * k.0)
            }
        }
        impl Div<f64> for $name {
            type Output = Self;
            fn div(self, k: f64) -> Self {
                Self(self.0 / k)
            }
        }
        impl Sum for $name {
            fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
                iter.fold(Self::ZERO, |a, b| a + b)
            }
        }
    };
}

macro_rules! impl_op {
    ($trait:ident, $method:ident, $ty:ident, $op:tt) => {
        impl $trait for $ty {
            type Output = $ty;
            fn $method(self, other: $ty) -> $ty {
                $ty(self.0 $op other.0)
            }
        }
    };
}

macro_rules! ratio {
    ($a:ident / $b:ident = $c:ident) => {
        impl Div<$b> for $a {
            type Output = $c;
            fn div(self, by: $b) -> $c {
                $c(self.0 / by.0)
            }
        }
        impl Mul<$b> for $c {
            type Output = $a;
            fn mul(self, by: $b) -> $a {
                $a(self.0 * by.0)
            }
        }
    };
}

unit!(
    /// A length.
    Meters, "m"
);
unit!(Seconds, "s");
unit!(
    /// How fast something is.
    #[must_use]
    Speed, "m/s"
);
unit!(Acceleration, "m/s²");
ratio!(Meters / Seconds = Speed);
ratio!(Speed / Seconds = Acceleration);

#[derive(Debug)]
struct Leg {
    name: &'static str,
    length: Meters,
    time: Seconds,
}

macro_rules! legs {
    ($($name:literal : $len:literal m in $t:literal s),* $(,)?) => {
        vec![$(Leg { name: $name, length: Meters($len as f64), time: Seconds($t as f64) }),*]
    };
}

fn main() {
    let trip = legs![
        "walk": 1200 m in 900 s,
        "bus": 8400 m in 1260 s,
        "train": 96_000 m in 3200.0 s,
    ];
    for leg in &trip {
        println!("{:<6}{:>12} {:>8} {:.2}", leg.name, leg.length.to_string(), leg.time.to_string(), leg.length / leg.time);
    }
    let length: Meters = trip.iter().map(|l| l.length).sum();
    let time: Seconds = trip.iter().map(|l| l.time).sum();
    println!("total {length} in {time}: {:.3}", length / time);
    let mut v = Speed::default();
    let a = Acceleration::new(9.81);
    for _ in 0..3 {
        v += a * Seconds(0.5);
    }
    println!("{v:.4} {:?} {}", -v, (v - Speed(20.0)).abs());
    println!("{:?} {}", 2.0 * Meters(1.5), Meters(3.0) / 2.0);
    println!("{}", Meters(3.0) > Meters::ZERO);
    println!("{:?}", trip[0]);
}

#[cfg(test)]
mod tests {
    use super::*;

    macro_rules! approx {
        ($a:expr, $b:expr) => {
            approx!($a, $b, 1e-9)
        };
        ($a:expr, $b:expr, $eps:expr) => {{
            let (a, b): (f64, f64) = ($a, $b);
            assert!((a - b).abs() < $eps, "{} = {} is not near {}", stringify!($a), a, b);
        }};
    }

    #[test]
    fn division() {
        approx!((Meters(10.0) / Seconds(4.0)).value(), 2.5);
        approx!((Speed(2.0) * Seconds(4.0)).value(), 8.0, 1e-3);
    }

    #[test]
    #[should_panic(expected = "is not near 3")]
    fn far() {
        approx!(Meters(1.0).0 + 1.0, 3.0);
    }
}
