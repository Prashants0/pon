//! Enums that know their names, made by one macro.
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

#[derive(Debug, PartialEq, Eq)]
pub struct UnknownName {
    pub what: &'static str,
    pub given: String,
}

impl fmt::Display for UnknownName {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "there is no {} called {:?}", self.what, self.given)
    }
}

impl std::error::Error for UnknownName {}

macro_rules! named_enum {
    (
        $(#[$outer:meta])*
        $vis:vis enum $Name:ident {
            $(
                $(#[$inner:meta])*
                $Variant:ident = $text:expr
            ),+ $(,)?
        }
    ) => {
        $(#[$outer])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        $vis enum $Name {
            $(
                $(#[$inner])*
                $Variant,
            )+
        }

        impl $Name {
            pub const ALL: &'static [$Name] = &[$($Name::$Variant),+];
            pub const COUNT: usize = [$(stringify!($Variant)),+].len();

            pub const fn as_str(self) -> &'static str {
                match self {
                    $($Name::$Variant => $text,)+
                }
            }

            pub fn variant_name(&self) -> &'static str {
                match *self {
                    $(Self::$Variant => stringify!($Variant),)+
                }
            }

            pub fn iter() -> impl Iterator<Item = $Name> {
                Self::ALL.iter().copied()
            }
        }

        impl fmt::Display for $Name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.pad(self.as_str())
            }
        }

        impl FromStr for $Name {
            type Err = UnknownName;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                match s {
                    $(x if x == $text => Ok($Name::$Variant),)+
                    _ => Err(UnknownName { what: stringify!($Name), given: s.to_owned() }),
                }
            }
        }

        impl TryFrom<u8> for $Name {
            type Error = u8;
            fn try_from(n: u8) -> Result<Self, u8> {
                $(if n == $Name::$Variant as u8 { return Ok($Name::$Variant); })+
                Err(n)
            }
        }
    };
}

named_enum! {
    /// How bad it is.
    pub enum Level {
        Error = "error",
        Warning = "warning",
        /// Only for those who asked.
        Info = "info",
        Debug = "debug",
    }
}

named_enum! {
    #[allow(dead_code)]
    enum Suit {
        Clubs = "♣",
        Diamonds = "♦",
        Hearts = "♥",
        Spades = "♠"
    }
}

fn count(text: &str) -> Result<BTreeMap<Level, usize>, UnknownName> {
    let mut found = BTreeMap::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (level, _) = line.split_once(':').unwrap_or((line, ""));
        *found.entry(level.parse::<Level>()?).or_insert(0) += 1;
    }
    Ok(found)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for level in Level::iter() {
        println!("[{level:>8}] [{level:<8}] {} {:?}", level.variant_name(), level);
    }
    println!("{} levels, {} suits", Level::COUNT, Suit::COUNT);
    let log = "
        error: no such file
        info: trying again
        info: third time
        warning: slow
    ";
    let found = count(log)?;
    println!("{found:?}");
    match count("error: a\nfatal: b") {
        Ok(_) => unreachable!("fatal is no level"),
        Err(e) => println!("{e}"),
    }
    let hand: Vec<Suit> = "♥♠♥".chars().map(|c| c.to_string().parse()).collect::<Result<_, _>>()?;
    println!("{hand:?} {}", hand.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("-"));
    println!("{:?} {:?}", Suit::try_from(2), Suit::try_from(9));
    const FIRST: &str = Level::Error.as_str();
    println!("{FIRST}");
    let bad: Result<Suit, _> = "x".parse();
    bad.map(|s| println!("{s}")).or_else(|e| {
        println!("{}", e.what);
        Ok::<(), UnknownName>(())
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for l in Level::iter() {
            assert_eq!(l.as_str().parse(), Ok(l));
        }
        for (i, s) in Suit::ALL.iter().enumerate() {
            assert_eq!(Suit::try_from(i as u8), Ok(*s), "suit number {i}");
        }
    }

    #[test]
    fn unknown() {
        assert!(matches!("x".parse::<Level>(), Err(UnknownName { what: "Level", .. })));
    }
}
