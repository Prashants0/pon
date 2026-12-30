//! Bit flags, as in the crate, but small.
use std::ops::{BitAnd, BitOr, BitOrAssign, Not, Sub};

macro_rules! bitflags {
    (
        $(#[$outer:meta])*
        $vis:vis struct $Name:ident: $T:ty {
            $(
                $(#[$inner:meta])*
                const $Flag:ident = $value:expr;
            )*
        }
        $($rest:tt)*
    ) => {
        $(#[$outer])*
        #[derive(Copy, Clone, PartialEq, Eq, Hash)]
        $vis struct $Name { bits: $T }

        #[allow(dead_code)]
        impl $Name {
            $( $(#[$inner])* pub const $Flag: Self = Self { bits: $value }; )*
            const NAMES: &'static [(&'static str, $T)] = &[$((stringify!($Flag), $value)),*];

            pub const fn bits(&self) -> $T { self.bits }
            pub const fn empty() -> Self { Self { bits: 0 } }
            pub const fn all() -> Self { Self { bits: 0 $(| $value)* } }
            pub const fn from_bits(bits: $T) -> Option<Self> {
                if bits & !Self::all().bits == 0 { Some(Self { bits }) } else { None }
            }
            pub const fn from_bits_truncate(bits: $T) -> Self { Self { bits: bits & Self::all().bits } }
            pub const fn is_empty(&self) -> bool { self.bits == 0 }
            pub const fn contains(&self, other: Self) -> bool { self.bits & other.bits == other.bits }
            pub const fn union(self, other: Self) -> Self { Self { bits: self.bits | other.bits } }
            pub fn insert(&mut self, other: Self) { self.bits |= other.bits; }
            pub fn remove(&mut self, other: Self) { self.bits &= !other.bits; }
            pub fn set(&mut self, other: Self, on: bool) { if on { self.insert(other) } else { self.remove(other) } }
        }
        impl BitOr for $Name { type Output = Self; fn bitor(self, o: Self) -> Self { self.union(o) } }
        impl BitAnd for $Name { type Output = Self; fn bitand(self, o: Self) -> Self { Self { bits: self.bits & o.bits } } }
        impl BitOrAssign for $Name { fn bitor_assign(&mut self, o: Self) { self.insert(o) } }
        impl Not for $Name { type Output = Self; fn not(self) -> Self { Self::from_bits_truncate(!self.bits) } }
        impl Sub for $Name { type Output = Self; fn sub(self, o: Self) -> Self { Self { bits: self.bits & !o.bits } } }
        impl std::fmt::Debug for $Name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                let mut first = true;
                for (name, bits) in Self::NAMES {
                    if self.bits & bits == *bits && bits.count_ones() == 1 {
                        if !std::mem::take(&mut first) { f.write_str(" | ")?; }
                        f.write_str(name)?;
                    }
                }
                if first { f.write_str("(empty)")?; }
                Ok(())
            }
        }
        impl std::iter::FromIterator<$Name> for $Name {
            fn from_iter<I: IntoIterator<Item = $Name>>(iter: I) -> Self { iter.into_iter().fold(Self::empty(), BitOr::bitor) }
        }
        bitflags! { $($rest)* }
    };
    () => {};
}

bitflags! {
    /// What may be done with a file.
    #[derive(PartialOrd, Ord)]
    pub struct Mode: u16 {
        const READ = 0b100;
        const WRITE = 0b010;
        /// Or enter it.
        const EXEC = 1;
        const ALL = Self::READ.bits | Self::WRITE.bits | Self::EXEC.bits;
    }

    struct Keys: u8 {
        const SHIFT = 1 << 0;
        const CTRL = 1 << 1;
        const ALT = 1 << 2;
        const META = 1 << 7;
    }
}

const DEFAULT: Mode = Mode::READ.union(Mode::WRITE);

fn octal(modes: [Mode; 3]) -> String { modes.iter().map(|m| m.bits().to_string()).collect() }

fn main() {
    let mut m = Mode::READ | Mode::EXEC;
    println!("{m:?} {:03b}", m.bits());
    m |= Mode::WRITE;
    println!("{m:?} {}", m == Mode::ALL);
    m.remove(Mode::READ);
    println!("{:?} {:?} {:?}", m, !m, m - Mode::EXEC);
    println!("{:?} {:?}", Mode::from_bits(9), Mode::from_bits_truncate(9));
    println!("{}", octal([Mode::all(), DEFAULT, Mode::READ]));
    let k: Keys = [Keys::ALT, Keys::META].into_iter().collect();
    println!("{k:?} {:#x} {:?}", k.bits(), Keys::empty());
    let mut k2 = Keys::all();
    k2.set(Keys::CTRL, false);
    println!("{k2:?} {} {}", k2.contains(k), (k2 & Keys::CTRL).is_empty());
    println!("{:?}", [DEFAULT, Mode::READ, Mode::EXEC].iter().max());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn laws() {
        for a in 0..8u16 {
            let a = Mode::from_bits(a).unwrap();
            assert_eq!(!!a, a);
            assert_eq!((a | !a), Mode::all());
            assert!((a & !a).is_empty());
        }
    }
}
