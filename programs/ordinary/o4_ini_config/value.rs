use std::fmt;
use std::str::FromStr;

/// What a value of the file can be read as.
pub trait FromValue: Sized {
    const EXPECTED: &'static str;
    fn from_value(text: &str) -> Option<Self>;
}

macro_rules! number {
    ($($t:ty => $what:literal),* $(,)?) => {
        $(impl FromValue for $t {
            const EXPECTED: &'static str = $what;
            fn from_value(text: &str) -> Option<Self> {
                text.replace('_', "").parse().ok()
            }
        })*
    };
}
number!(u16 => "a port number", u32 => "a whole number", u64 => "a whole number", usize => "a count", f64 => "a number");

impl FromValue for String {
    const EXPECTED: &'static str = "text";
    fn from_value(text: &str) -> Option<Self> {
        Some(text.to_string())
    }
}

impl FromValue for bool {
    const EXPECTED: &'static str = "yes or no";
    fn from_value(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "yes" | "true" | "on" | "1" => Some(true),
            "no" | "false" | "off" | "0" => Some(false),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Duration {
    millis: u64,
}

impl Duration {
    pub fn from_millis(millis: u64) -> Self {
        Duration { millis }
    }
    pub fn as_millis(self) -> u64 {
        self.millis
    }
}

impl FromStr for Duration {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        let digits = s.bytes().take_while(u8::is_ascii_digit).count();
        let (number, unit) = s.split_at(digits);
        let n: u64 = number.parse().map_err(|_| ())?;
        let scale = match unit.trim() {
            "ms" => 1,
            "s" | "" => 1000,
            "m" => 60_000,
            "h" => 3_600_000,
            _ => return Err(()),
        };
        Ok(Duration { millis: n * scale })
    }
}

impl fmt::Display for Duration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.millis % 1000 == 0 {
            write!(f, "{}s", self.millis / 1000)
        } else {
            write!(f, "{}.{:03}s", self.millis / 1000, self.millis % 1000)
        }
    }
}

impl FromValue for Duration {
    const EXPECTED: &'static str = "a duration like 30s or 250ms";
    fn from_value(text: &str) -> Option<Self> {
        text.parse().ok()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size(u64);

impl Size {
    pub fn bytes(self) -> u64 {
        self.0
    }
}

impl FromValue for Size {
    const EXPECTED: &'static str = "a size like 10mb";
    fn from_value(text: &str) -> Option<Self> {
        let lower = text.to_ascii_lowercase();
        let units: [(&str, u64); 4] = [("kb", 1 << 10), ("mb", 1 << 20), ("gb", 1 << 30), ("b", 1)];
        for (suffix, scale) in units {
            if let Some(number) = lower.strip_suffix(suffix) {
                return number.trim().parse::<u64>().ok().map(|n| Size(n * scale));
            }
        }
        lower.parse().ok().map(Size)
    }
}
