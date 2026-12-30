//! Roman numerals and number words, tested.
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Roman(u16);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RomanError { OutOfRange(u32), BadLetter { letter: char, index: usize }, NotCanonical { given: String, better: Roman }, Empty }

const STEPS: [(u16, &str); 13] = [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")];

impl TryFrom<u32> for Roman {
    type Error = RomanError;
    fn try_from(n: u32) -> Result<Self, Self::Error> { match n { 1..=3999 => Ok(Roman(n as u16)), _ => Err(RomanError::OutOfRange(n)) } }
}
impl From<Roman> for u32 { fn from(r: Roman) -> u32 { r.0.into() } }
impl fmt::Display for Roman {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut n = self.0;
        let mut s = String::new();
        for (value, letters) in STEPS { while n >= value { s.push_str(letters); n -= value; } }
        f.pad(&s)
    }
}
impl FromStr for Roman {
    type Err = RomanError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.is_empty() { return Err(RomanError::Empty) }
        let values = s.chars().enumerate().map(|(index, letter)| match letter.to_ascii_uppercase() {
            'I' => Ok(1u32), 'V' => Ok(5), 'X' => Ok(10), 'L' => Ok(50), 'C' => Ok(100), 'D' => Ok(500), 'M' => Ok(1000),
            _ => Err(RomanError::BadLetter { letter, index }),
        }).collect::<Result<Vec<_>, _>>()?;
        let total = values.iter().zip(values.iter().skip(1).chain(&[0])).fold(0i64, |sum, (&a, &b)| sum + if a < b { -(a as i64) } else { a as i64 });
        let r = Roman::try_from(u32::try_from(total).unwrap_or(0))?;
        if r.to_string().eq_ignore_ascii_case(s) { Ok(r) } else { Err(RomanError::NotCanonical { given: s.to_string(), better: r }) }
    }
}

pub fn words(n: u64) -> String {
    const SMALL: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
    const TENS: [&str; 8] = ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    match n {
        0..=19 => SMALL[n as usize].into(),
        20..=99 => { let t = TENS[(n / 10 - 2) as usize]; if n % 10 == 0 { t.to_string() } else { format!("{t}-{}", SMALL[(n % 10) as usize]) } }
        100..=999 => { let rest = n % 100; let h = format!("{} hundred", words(n / 100)); if rest == 0 { h } else { h + " and " + &words(rest) } }
        _ => {
            let (unit, name) = [(10u64.pow(9), "billion"), (1_000_000, "million"), (1000, "thousand")].into_iter().find(|(u, _)| n >= *u).unwrap();
            let rest = n % unit;
            [words(n / unit), name.to_string()].join(" ") + &match rest { 0 => String::new(), 1..100 => format!(" and {}", words(rest)), _ => format!(" {}", words(rest)) }
        }
    }
}

fn main() {
    for n in [1, 14, 1999, 3888, 4000] { match Roman::try_from(n) { Ok(r) => println!("{n} = {r:>12} = {}", words(n.into())), Err(e) => println!("{e:?}") } }
    for s in ["xiv", "IC", "MMXXVI", "Q"] { println!("{s}: {:?}", s.parse::<Roman>()); }
}

#[cfg(test)]
mod tests {
    use super::*;

    macro_rules! roman_cases {
        ($($name:ident: $n:expr => $text:literal,)+) => { $(
            #[test]
            fn $name() {
                let r = Roman::try_from($n).unwrap();
                assert_eq!(r.to_string(), $text);
                assert_eq!($text.parse(), Ok(r), "back from {}", $text);
            }
        )+ };
    }
    roman_cases! { one: 1 => "I", four: 4 => "IV", forty_nine: 49 => "XLIX", year: 1994 => "MCMXCIV", largest: 3999 => "MMMCMXCIX", }

    #[test]
    fn all_go_round() { assert!((1..=3999).all(|n| Roman::try_from(n).unwrap().to_string().parse::<Roman>().map(u32::from) == Ok(n))); }

    #[test]
    fn refuses() {
        assert_eq!("".parse::<Roman>(), Err(RomanError::Empty));
        assert_eq!("XIZ".parse::<Roman>().unwrap_err(), RomanError::BadLetter { letter: 'Z', index: 2 });
        assert!(matches!("IIII".parse::<Roman>(), Err(RomanError::NotCanonical { better: Roman(4), .. })));
        assert!(matches!(Roman::try_from(4000), Err(RomanError::OutOfRange(n)) if n == 4000));
        let e: Result<Roman, _> = 0u32.try_into();
        assert!(e.is_err());
    }
    #[test]
    fn pads() { assert_eq!(format!("[{:>6}|{:<5}|{:*^7}]", Roman(9), Roman(12), Roman(5)), "[    IX|XII  |***V***]"); }

    #[test]
    fn spells() {
        for (n, s) in [(0, "zero"), (13, "thirteen"), (40, "forty"), (99, "ninety-nine"), (300, "three hundred"), (1_001, "one thousand and one"), (12_345_678, "twelve million three hundred and forty-five thousand six hundred and seventy-eight")] { assert_eq!(words(n), s, "{n}"); }
        let longest = (0..1000).map(words).max_by_key(String::len).unwrap();
        assert_eq!(longest, "eight hundred and seventy-eight");
    }
    #[test]
    #[ignore = "slow"]
    fn many() { assert_eq!((0..100_000).map(|n| words(n).len()).sum::<usize>(), 0); }
}
