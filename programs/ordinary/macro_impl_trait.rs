//! One trait for many number types, written once.
use std::fmt::{self, Display};
use std::ops::{Add, Mul, Neg, Sub};

trait Number: Copy + Display + PartialOrd {
    const NAME: &'static str;
    const BITS: u32;
    const ZERO: Self;
    const MAX: Self;
    fn half(self) -> Self;
    fn checked_double(self) -> Option<Self>;
    fn describe(self) -> String {
        format!("{self}: {} of {} bits", Self::NAME, Self::BITS)
    }
}

macro_rules! impl_number_for {
    ($($t:ty),+ $(,)?) => {
        $(
            impl Number for $t {
                const NAME: &'static str = stringify!($t);
                const BITS: u32 = <$t>::BITS;
                const ZERO: Self = 0;
                const MAX: Self = <$t>::MAX;
                fn half(self) -> Self {
                    self / 2
                }
                fn checked_double(self) -> Option<Self> {
                    self.checked_mul(2)
                }
            }
        )+
    };
}

impl_number_for!(i8, i16, i32, i64, u8, u16, u32, u64, usize);

fn largest<T: Number>(items: &[T]) -> T {
    let mut best = T::ZERO;
    for &item in items {
        if item > best {
            best = item;
        }
    }
    best
}

fn doublings<T: Number>(from: T) -> u32 {
    let mut steps = 0;
    let mut now = from;
    while let Some(next) = now.checked_double() {
        now = next;
        steps += 1;
    }
    steps
}

macro_rules! vector {
    ($(#[$meta:meta])* $name:ident { $($field:ident),+ }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq)]
        struct $name {
            $($field: f64),+
        }
        impl $name {
            fn new($($field: f64),+) -> Self {
                Self { $($field),+ }
            }
            fn dot(self, other: Self) -> f64 {
                0.0 $(+ self.$field * other.$field)+
            }
            fn length(self) -> f64 {
                self.dot(self).sqrt()
            }
        }
        impl Add for $name {
            type Output = Self;
            fn add(self, other: Self) -> Self {
                Self { $($field: self.$field + other.$field),+ }
            }
        }
        impl Sub for $name {
            type Output = Self;
            fn sub(self, other: Self) -> Self {
                Self { $($field: self.$field - other.$field),+ }
            }
        }
        impl Mul<f64> for $name {
            type Output = Self;
            fn mul(self, by: f64) -> Self {
                Self { $($field: self.$field * by),+ }
            }
        }
        impl Neg for $name {
            type Output = Self;
            fn neg(self) -> Self {
                Self { $($field: -self.$field),+ }
            }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}(", stringify!($name))?;
                let mut first = true;
                $(
                    if !first {
                        write!(f, ", ")?;
                    }
                    first = false;
                    write!(f, "{}={}", stringify!($field), self.$field)?;
                )+
                let _ = first;
                write!(f, ")")
            }
        }
    };
}

vector! {
    /// A point on a sheet of paper.
    Vec2 { x, y }
}
vector!(Vec3 { x, y, z });

fn main() {
    println!("{}", 7i8.describe());
    println!("{}", 40_000u16.describe());
    println!("{}", (-5i64).half().describe());
    println!("{} {} {}", largest(&[3u8, 9, 4]), largest(&[-3, -9]), largest(&[1usize, 1 << 40]));
    println!("{} {} {}", doublings(1i8), doublings(1u32), doublings(3u64));
    println!("{} {}", <u8 as Number>::MAX, <i16 as Number>::MAX);
    let (a, b) = (Vec2::new(3.0, 4.0), Vec2::new(0.5, -1.0));
    println!("{} {} {}", a + b, a - b, -(a * 2.0));
    println!("{} {}", a.length(), a.dot(b));
    let c = Vec3::new(1.0, 2.0, 2.0);
    println!("{c} {} {:?}", c.length(), c + -c);
    assert_eq!(c * 2.0, c + c);
}
