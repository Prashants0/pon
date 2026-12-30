//! Calendar arithmetic without a library.
use std::fmt;
use std::ops::{Add, AddAssign, Sub};
use std::str::FromStr;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Date { year: i32, month: u8, day: u8 }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Weekday { Mon = 1, Tue, Wed, Thu, Fri, Sat, Sun }
impl Weekday {
    const ALL: [Weekday; 7] = [Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri, Weekday::Sat, Weekday::Sun];
    fn is_weekend(self) -> bool { self as u8 >= Weekday::Sat as u8 }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Days(pub i64);

#[derive(Debug, PartialEq, Eq)]
pub enum DateError { Format, Month(u8), Day { month: u8, day: u8 }, Number(std::num::ParseIntError) }
impl From<std::num::ParseIntError> for DateError { fn from(e: std::num::ParseIntError) -> Self { DateError::Number(e) } }

pub const fn is_leap(year: i32) -> bool { year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) }
pub const fn month_len(year: i32, month: u8) -> u8 {
    match month { 2 if is_leap(year) => 29, 2 => 28, 4 | 6 | 9 | 11 => 30, _ => 31 }
}

impl Date {
    pub const EPOCH: Date = Date { year: 1970, month: 1, day: 1 };
    pub fn new(year: i32, month: u8, day: u8) -> Result<Date, DateError> {
        if !(1..=12).contains(&month) { return Err(DateError::Month(month)) }
        if day == 0 || day > month_len(year, month) { return Err(DateError::Day { month, day }) }
        Ok(Date { year, month, day })
    }
    /// Days since the first of January 1970.
    pub fn number(self) -> i64 {
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let mp = (i64::from(self.month) + 9) % 12;
        let doy = (153 * mp + 2) / 5 + i64::from(self.day) - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    }
    pub fn from_number(n: i64) -> Date {
        let z = n + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        Date { year: (yoe + era * 400) as i32 + i32::from(month <= 2), month, day }
    }
    pub fn weekday(self) -> Weekday { Weekday::ALL[(self.number() + 3).rem_euclid(7) as usize] }
    pub fn add_months(self, n: i32) -> Date {
        let total = self.year * 12 + i32::from(self.month) - 1 + n;
        let (year, month) = (total.div_euclid(12), total.rem_euclid(12) as u8 + 1);
        Date { year, month, day: self.day.min(month_len(year, month)) }
    }
    pub fn until(self, end: Date) -> impl Iterator<Item = Date> + Clone { (self.number()..end.number()).map(Date::from_number) }
}
impl Add<Days> for Date { type Output = Date; fn add(self, d: Days) -> Date { Date::from_number(self.number() + d.0) } }
impl Sub<Days> for Date { type Output = Date; fn sub(self, d: Days) -> Date { self + Days(-d.0) } }
impl Sub for Date { type Output = Days; fn sub(self, o: Date) -> Days { Days(self.number() - o.number()) } }
impl AddAssign<Days> for Date { fn add_assign(&mut self, d: Days) { *self = *self + d } }
impl fmt::Display for Date { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day) } }
impl FromStr for Date {
    type Err = DateError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut parts = s.splitn(3, '-');
        let mut next = || parts.next().ok_or(DateError::Format);
        let (y, m, d) = (next()?, next()?, next()?);
        Date::new(y.parse()?, m.parse()?, d.parse()?)
    }
}

fn calendar(year: i32, month: u8) -> String {
    let first = Date::new(year, month, 1).unwrap();
    let mut s = format!("{:^20}\nMo Tu We Th Fr Sa Su\n", format!("{year}/{month:02}"));
    let lead = first.weekday() as usize - 1;
    s.push_str(&"   ".repeat(lead));
    for d in first.until(first.add_months(1)) {
        s += &format!("{:>2}", d.day);
        s.push(if d.weekday() == Weekday::Sun { '\n' } else { ' ' });
    }
    s.trim_end().to_owned()
}

fn main() {
    let d: Date = "2024-02-29".parse().unwrap();
    println!("{d} {:?} #{} {}", d.weekday(), d.number(), d == Date::from_number(d.number()));
    println!("{} {} {}", d.add_months(12), d.add_months(-3), d + Days(366));
    println!("{:?}", "2024-12-25".parse::<Date>().unwrap() - d);
    for s in ["2023-02-29", "2023-13-01", "2023-1", "x-1-1", "2000-02-29", "1900-02-29"] {
        println!("{s:>10}: {:?}", s.parse::<Date>());
    }
    println!("{}", calendar(2026, 12));
    let start = Date::new(2026, 12, 21).unwrap();
    let work = start.until(start.add_months(1)).filter(|d| !d.weekday().is_weekend());
    println!("{} working days, last {}", work.clone().count(), work.last().unwrap());
    let mut all: Vec<Date> = ["1999-12-31", "1969-07-20", "2038-01-19"].iter().filter_map(|s| s.parse().ok()).collect();
    all.push(Date::EPOCH);
    all.sort();
    println!("{}", all.iter().map(|d| format!("{d}={}", d.number())).collect::<Vec<_>>().join(" "));
    let mut run = Date::EPOCH;
    while run.year < 2001 { run += Days(1000) }
    println!("{run} {:?} {}", run.weekday(), (-800..800).map(|n| n * 997).all(|n| Date::from_number(n).number() == n));
}
