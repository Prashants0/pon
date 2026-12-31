use std::fmt;
use std::num::{ParseFloatError, ParseIntError};
use std::str::FromStr;

/// Seconds since the start of 1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stamp(pub u64);

#[derive(Debug, PartialEq)]
pub enum ParseError {
    Shape(String),
    Number(ParseIntError),
    Value { text: String, source: ParseFloatError },
    Range { what: &'static str, value: u64 },
    Fields(usize),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Shape(text) => write!(f, "`{text}` is not like 2026-03-01T00:00:00"),
            ParseError::Number(e) => write!(f, "time: {e}"),
            ParseError::Value { text, source } => write!(f, "value `{text}`: {source}"),
            ParseError::Range { what, value } => write!(f, "there is no {what} {value}"),
            ParseError::Fields(n) => write!(f, "3 fields wanted, {n} found"),
        }
    }
}

impl std::error::Error for ParseError {}

impl From<ParseIntError> for ParseError {
    fn from(e: ParseIntError) -> Self {
        ParseError::Number(e)
    }
}

const fn leap(year: u64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

const fn days_in(year: u64, month: u64) -> u64 {
    match month {
        2 => 28 + leap(year) as u64,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn within(what: &'static str, value: u64, range: std::ops::RangeInclusive<u64>) -> Result<u64, ParseError> {
    if range.contains(&value) { Ok(value) } else { Err(ParseError::Range { what, value }) }
}

impl FromStr for Stamp {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Stamp, ParseError> {
        let shape = || ParseError::Shape(s.to_string());
        let (date, time) = s.split_once('T').ok_or_else(shape)?;
        let mut numbers = [0u64; 6];
        let pieces = date.split('-').chain(time.split(':'));
        let mut count = 0;
        for (slot, piece) in numbers.iter_mut().zip(pieces.clone()) {
            *slot = piece.parse()?;
            count += 1;
        }
        if count != 6 || pieces.count() != 6 {
            return Err(shape());
        }
        let [year, month, day, hour, minute, second] = numbers;
        within("year", year, 1970..=9999)?;
        within("month", month, 1..=12)?;
        within("day", day, 1..=days_in(year, month))?;
        within("hour", hour, 0..=23)?;
        within("minute", minute, 0..=59)?;
        within("second", second, 0..=59)?;
        let days: u64 = (1970..year).map(|y| 365 + leap(y) as u64).sum::<u64>() + (1..month).map(|m| days_in(year, m)).sum::<u64>() + day - 1;
        Ok(Stamp(((days * 24 + hour) * 60 + minute) * 60 + second))
    }
}

impl Stamp {
    fn ymd(self) -> (u64, u64, u64) {
        let mut days = self.0 / 86_400;
        let mut year = 1970;
        while days >= 365 + leap(year) as u64 {
            days -= 365 + leap(year) as u64;
            year += 1;
        }
        let mut month = 1;
        while days >= days_in(year, month) {
            days -= days_in(year, month);
            month += 1;
        }
        (year, month, days + 1)
    }
    pub fn date(self) -> String {
        let (y, m, d) = self.ymd();
        format!("{y:04}-{m:02}-{d:02}")
    }
    pub fn clock(self) -> String {
        let s = self.0 % 86_400;
        if s % 60 == 0 { format!("{:02}:{:02}", s / 3600, s / 60 % 60) } else { format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) }
    }
    /// 1 is Monday.
    pub fn weekday(self) -> u64 {
        (self.0 / 86_400 + 3) % 7 + 1
    }
}

impl fmt::Display for Stamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = self.0 % 86_400;
        write!(f, "{}T{:02}:{:02}:{:02}", self.date(), s / 3600, s / 60 % 60, s % 60)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading<'a> {
    pub at: Stamp,
    pub sensor: &'a str,
    pub value: f64,
}

impl<'a> Reading<'a> {
    pub fn parse(line: &'a str) -> Result<Reading<'a>, ParseError> {
        let fields: Vec<&'a str> = line.split(' ').collect();
        let [at, sensor, value] = fields[..] else {
            return Err(ParseError::Fields(if line.is_empty() { 0 } else { fields.len() }));
        };
        Ok(Reading {
            at: at.parse()?,
            sensor,
            value: value.parse().map_err(|source| ParseError::Value { text: value.to_string(), source })?,
        })
    }
}
