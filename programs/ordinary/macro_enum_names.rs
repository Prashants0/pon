//! An enum that knows its names: to text, from text, and all of its values.
use std::fmt;
use std::str::FromStr;

macro_rules! named_enum {
    ($(#[$meta:meta])* enum $name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
        enum $name {
            $($variant),+
        }

        impl $name {
            const ALL: &'static [$name] = &[$($name::$variant),+];

            fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.pad(self.as_str())
            }
        }

        impl FromStr for $name {
            type Err = String;
            fn from_str(text: &str) -> Result<Self, Self::Err> {
                match text {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(format!("`{text}` is no {}, but {}", stringify!($name), [$($text),+].join(" or "))),
                }
            }
        }
    };
}

named_enum! {
    /// How bad it is.
    enum Level {
        Debug = "debug",
        Info = "info",
        Warning = "warning",
        Error = "error",
    }
}

named_enum! {
    enum Suit { Clubs = "♣", Diamonds = "♦", Hearts = "♥", Spades = "♠" }
}

struct Entry {
    level: Level,
    text: String,
}

fn parse(line: &str) -> Result<Entry, String> {
    let (level, text) = line.split_once(": ").ok_or_else(|| format!("no level in {line:?}"))?;
    Ok(Entry { level: level.parse()?, text: text.to_string() })
}

fn main() {
    let log = "info: started\ndebug: 3 files\nwarning: slow disk\nfatal: what\nerror: no space\nnothing";
    let mut counts = [0; Level::ALL.len()];
    for line in log.lines() {
        match parse(line) {
            Ok(e) => {
                counts[e.level as usize] += 1;
                if e.level >= Level::Info {
                    println!("[{:>8}] {}", e.level, e.text);
                }
            }
            Err(e) => println!("error: {e}"),
        }
    }
    for (level, count) in Level::ALL.iter().zip(counts) {
        println!("{level:?} {count}");
    }
    let suits: Vec<String> = Suit::ALL.iter().map(|s| s.to_string()).collect();
    println!("{} {:?}", suits.join(""), "♥".parse::<Suit>());
    println!("{:?} {}", "x".parse::<Suit>(), Suit::Clubs < Suit::Spades);
}
