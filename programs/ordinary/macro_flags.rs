//! Sets of flags as numbers, declared like an enum.
macro_rules! flags {
    ($(#[$outer:meta])* $vis:vis struct $name:ident: $repr:ty {
        $($(#[$inner:meta])* const $flag:ident = $value:expr;)*
    }) => {
        $(#[$outer])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        $vis struct $name {
            bits: $repr,
        }

        #[allow(dead_code)]
        impl $name {
            $($(#[$inner])* pub const $flag: $name = $name { bits: $value };)*

            pub const fn empty() -> Self {
                $name { bits: 0 }
            }
            pub const fn all() -> Self {
                $name { bits: 0 $(| $value)* }
            }
            pub const fn bits(&self) -> $repr {
                self.bits
            }
            pub fn from_bits(bits: $repr) -> Option<Self> {
                if bits & !Self::all().bits == 0 { Some($name { bits }) } else { None }
            }
            pub fn is_empty(&self) -> bool {
                self.bits == 0
            }
            pub fn contains(&self, other: Self) -> bool {
                self.bits & other.bits == other.bits
            }
            pub fn insert(&mut self, other: Self) {
                self.bits |= other.bits;
            }
            pub fn remove(&mut self, other: Self) {
                self.bits &= !other.bits;
            }
        }

        impl std::ops::BitOr for $name {
            type Output = Self;
            fn bitor(self, other: Self) -> Self {
                $name { bits: self.bits | other.bits }
            }
        }
        impl std::ops::BitAnd for $name {
            type Output = Self;
            fn bitand(self, other: Self) -> Self {
                $name { bits: self.bits & other.bits }
            }
        }
        impl std::ops::Not for $name {
            type Output = Self;
            fn not(self) -> Self {
                $name { bits: !self.bits & Self::all().bits }
            }
        }
        impl std::ops::BitOrAssign for $name {
            fn bitor_assign(&mut self, other: Self) {
                self.bits |= other.bits;
            }
        }
        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                let mut first = true;
                $(
                    if self.contains($name::$flag) {
                        if !first {
                            f.write_str(" | ")?;
                        }
                        first = false;
                        f.write_str(stringify!($flag))?;
                    }
                )*
                if first { f.write_str("(empty)") } else { Ok(()) }
            }
        }
    };
}

flags! {
    /// What may be done with a file.
    pub struct Mode: u8 {
        const READ = 0b001;
        const WRITE = 0b010;
        /// Run it as a program.
        const EXECUTE = 0b100;
    }
}

flags! {
    struct Style: u32 {
        const BOLD = 1;
        const ITALIC = 1 << 1;
        const UNDERLINE = 1 << 2;
        const COLOR = 0xff00;
    }
}

fn describe(mode: Mode) -> String {
    let mut text = String::new();
    for (flag, c) in [(Mode::READ, 'r'), (Mode::WRITE, 'w'), (Mode::EXECUTE, 'x')] {
        text.push(if mode.contains(flag) { c } else { '-' });
    }
    text
}

fn main() {
    let mut mode = Mode::READ | Mode::WRITE;
    println!("{mode:?} {} {}", describe(mode), mode.bits());
    mode.insert(Mode::EXECUTE);
    mode.remove(Mode::WRITE);
    println!("{mode:?} {} {:?}", describe(mode), !mode);
    println!("{:?} {:?}", Mode::empty(), Mode::all());
    println!("{:?} {:?}", Mode::from_bits(3), Mode::from_bits(8));
    println!("{}", (mode & Mode::WRITE).is_empty());

    let mut style = Style::empty();
    style |= Style::ITALIC;
    style |= Style::COLOR;
    println!("{style:?} {:#x} {:#x}", style.bits(), Style::all().bits());
    println!("{} {}", Style::BOLD < Style::ITALIC, style == Style::ITALIC | Style::COLOR);
}
