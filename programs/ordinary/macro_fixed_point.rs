//! Fixed-point numbers for each width, macros that make modules, and constants made at compile time.
use std::fmt;

macro_rules! fixed_point {
    ($($module:ident: $name:ident($inner:ty, $wide:ty), $frac:expr;)+) => { $(
        pub mod $module {
            use super::*;
            use std::ops::*;
            pub const FRACTION: u32 = $frac;
            const ONE: $inner = 1 << FRACTION;
            #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
            pub struct $name($inner);
            impl $name {
                pub const MAX: Self = Self(<$inner>::MAX);
                pub const MIN: Self = Self(<$inner>::MIN);
                pub const fn from_int(n: $inner) -> Self { Self(n << FRACTION) }
                pub const fn ratio(a: $inner, b: $inner) -> Self { Self((((a as $wide) << FRACTION) / b as $wide) as $inner) }
                pub const fn raw(self) -> $inner { self.0 }
                pub fn to_f64(self) -> f64 { self.0 as f64 / ONE as f64 }
                pub fn checked_mul(self, o: Self) -> Option<Self> { <$inner>::try_from((self.0 as $wide * o.0 as $wide) >> FRACTION).ok().map(Self) }
                pub fn sqrt(self) -> Option<Self> {
                    if self.0 < 0 { return None; }
                    let mut x = self.0.max(ONE);
                    loop {
                        let next = ((x as $wide + ((self.0 as $wide) << FRACTION) / x as $wide) / 2) as $inner;
                        if next >= x { return Some(Self(x)); }
                        x = next;
                    }
                }
            }
            $crate::fixed_ops!($name, $inner, $wide; Add add +, Sub sub -);
            impl Mul for $name { type Output = Self; fn mul(self, o: Self) -> Self { self.checked_mul(o).expect(concat!(stringify!($name), " overflow")) } }
            impl Div for $name { type Output = Self; fn div(self, o: Self) -> Self { Self((((self.0 as $wide) << FRACTION) / o.0 as $wide) as $inner) } }
            impl fmt::Display for $name { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { fmt::Display::fmt(&self.to_f64(), f) } }
            impl fmt::Debug for $name { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}({} / {})", stringify!($name), self.0, ONE) } }
        }
        pub use $module::$name;
    )+ };
}
#[macro_export]
macro_rules! fixed_ops {
    ($name:ident, $inner:ty, $wide:ty; $($tr:ident $f:ident $op:tt),+) => { $(
        impl $tr for $name { type Output = Self; fn $f(self, o: Self) -> Self { Self(self.0 $op o.0) } }
        impl $tr<$inner> for $name { type Output = Self; fn $f(self, o: $inner) -> Self { self $op Self::from_int(o) } }
    )+ };
}
fixed_point! {
    small: Fix8(i16, i32), 8;
    big: Fix16(i32, i64), if cfg!(any()) { 1 } else { 16 };
}

macro_rules! table {
    ($(#[$m:meta])* $name:ident: [$t:ty; $n:expr] = |$i:ident| $e:expr) => {
        $(#[$m])* static $name: [$t; $n] = { let mut a = [0 as $t; $n]; let mut $i = 0; while $i < $n { a[$i] = $e; $i += 1; } a };
    };
}
table!(SQUARES: [u32; 12] = |i| (i * i) as u32);
table!(/// Of CRC-8.
    CRC: [u8; 256] = |i| { let mut c = i as u8; let mut k = 0; while k < 8 { c = if c & 0x80 != 0 { c << 1 ^ 0x07 } else { c << 1 }; k += 1; } c });

fn crc(s: &[u8]) -> u8 { s.iter().fold(0, |c, b| CRC[(c ^ b) as usize]) }
const THIRD: Fix16 = Fix16::ratio(1, 3);

fn mandel(cx: Fix16, cy: Fix16) -> u32 {
    let (mut x, mut y) = (Fix16::default(), Fix16::default());
    for n in 0..30 {
        let (xx, yy) = (x * x, y * y);
        if xx + yy > Fix16::from_int(4) { return n; }
        (x, y) = (xx - yy + cx, x * y + x * y + cy);
    }
    30
}

fn main() {
    println!("{:.4} {:?} {}", THIRD, THIRD, THIRD.raw());
    println!("{:?} {:?}", Fix8::ratio(7, 2) + 1, Fix8::from_int(3) / Fix8::from_int(8));
    println!("{:?} {:?}", Fix16::from_int(2).sqrt().map(|x| format!("{x:.3}")), (Fix8::default() - 1).sqrt());
    println!("{:?} {:?}", Fix8::from_int(100).checked_mul(Fix8::from_int(2)), Fix8::MAX);
    println!("{} {}", small::FRACTION, big::FRACTION);
    for row in -4..=4 {
        let line: String = (-10..5).map(|c| match mandel(Fix16::ratio(c, 5), Fix16::ratio(row, 4)) { 30 => '#', 6.. => '+', 3.. => '.', _ => ' ' }).collect();
        println!("{}", line.trim_end());
    }
    println!("{:?} {:#04x}", SQUARES, crc(b"123456789"));
    let big = Fix8::from_int(20) * Fix8::from_int(20);
    println!("{big}");
}
