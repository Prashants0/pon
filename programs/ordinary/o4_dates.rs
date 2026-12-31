// A calendar date of its own: parsing in three forms, formatting, differences, weekdays and working days.
use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, Sub};
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Date {
    year: i32,
    month: u8,
    day: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

#[derive(Debug, PartialEq, Eq)]
enum DateError {
    Format(String),
    Month(u32),
    Day { day: u32, month: u8, year: i32 },
    UnknownMonth(String),
}

impl fmt::Display for DateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DateError::Format(s) => write!(f, "`{s}` is no date; write 2024-02-29, 29.02.2024 or 29 Feb 2024"),
            DateError::Month(m) => write!(f, "there is no month {m}"),
            DateError::Day { day, month, year } => write!(f, "{} {year} has no day {day}", MONTHS[*month as usize - 1]),
            DateError::UnknownMonth(m) => write!(f, "`{m}` is no month"),
        }
    }
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in(year: i32, month: u8) -> u8 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Date {
    fn new(year: i32, month: u32, day: u32) -> Result<Date, DateError> {
        if !(1..=12).contains(&month) {
            return Err(DateError::Month(month));
        }
        let month = month as u8;
        if day == 0 || day > days_in(year, month) as u32 {
            return Err(DateError::Day { day, month, year });
        }
        Ok(Date { year, month, day: day as u8 })
    }

    /// Days since 1970-01-01.
    fn ordinal(self) -> i64 {
        let y = if self.month <= 2 { self.year - 1 } else { self.year } as i64;
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let m = self.month as i64;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + self.day as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146097 + doe - 719468
    }

    fn from_ordinal(days: i64) -> Date {
        let z = days + 719468;
        let era = z.div_euclid(146097);
        let doe = z.rem_euclid(146097);
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
        Date { year, month, day }
    }

    fn weekday(self) -> Weekday {
        const DAYS: [Weekday; 7] = [Weekday::Thu, Weekday::Fri, Weekday::Sat, Weekday::Sun, Weekday::Mon, Weekday::Tue, Weekday::Wed];
        DAYS[self.ordinal().rem_euclid(7) as usize]
    }

    fn add_months(self, months: i32) -> Date {
        let total = self.year * 12 + self.month as i32 - 1 + months;
        let (year, month) = (total.div_euclid(12), total.rem_euclid(12) as u8 + 1);
        Date { year, month, day: self.day.min(days_in(year, month)) }
    }

    fn working_days_until(self, end: Date) -> usize {
        self.until(end).filter(|d| !matches!(d.weekday(), Weekday::Sat | Weekday::Sun)).count()
    }

    fn until(self, end: Date) -> impl Iterator<Item = Date> {
        (self.ordinal()..end.ordinal()).map(Date::from_ordinal)
    }

    fn week_number(self) -> u32 {
        let thursday = self + (3 - self.weekday() as i64);
        let first = Date { year: thursday.year, month: 1, day: 1 };
        ((thursday - first) / 7 + 1) as u32
    }
}

impl PartialOrd for Date {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Date {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.year, self.month, self.day).cmp(&(other.year, other.month, other.day))
    }
}
impl Add<i64> for Date {
    type Output = Date;
    fn add(self, days: i64) -> Date {
        Date::from_ordinal(self.ordinal() + days)
    }
}
impl Sub for Date {
    type Output = i64;
    fn sub(self, other: Date) -> i64 {
        self.ordinal() - other.ordinal()
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if f.alternate() {
            write!(f, "{:?}, {} {} {}", self.weekday(), self.day, MONTHS[self.month as usize - 1], self.year)
        } else {
            write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
        }
    }
}

impl FromStr for Date {
    type Err = DateError;
    fn from_str(s: &str) -> Result<Date, DateError> {
        let s = s.trim();
        let bad = || DateError::Format(s.to_string());
        let number = |t: &str| t.parse::<u32>().map_err(|_| bad());
        let parts: Vec<&str> = s.split(['-', '.', ' ']).filter(|p| !p.is_empty()).collect();
        let [a, b, c] = parts[..] else { return Err(bad()) };
        if s.contains('-') {
            return Date::new(a.parse().map_err(|_| bad())?, number(b)?, number(c)?);
        }
        let month = match b.parse::<u32>() {
            Ok(m) => m,
            Err(_) if b.len() >= 3 => {
                let lower = b.to_lowercase();
                1 + MONTHS.iter().position(|m| m.to_lowercase().starts_with(&lower)).ok_or_else(|| DateError::UnknownMonth(b.to_string()))? as u32
            }
            Err(_) => return Err(bad()),
        };
        Date::new(c.parse().map_err(|_| bad())?, month, number(a)?)
    }
}

fn main() {
    let inputs = ["2024-02-29", "29.02.2023", "1 jan 2000", "31 December 1999", "15.8.1947", "2024-13-01", "30 Febtober 2020", "2024/01/01", "7 ma 2021", "0.1.2020", "12 Mar 2021", " 1970-01-01 ", "9999-12-31", "abc"];
    let mut dates: Vec<Date> = Vec::new();
    for input in inputs {
        match input.parse::<Date>() {
            Ok(d) => {
                println!("{input:<18} {d}  {d:#}  day {} week {}", d.ordinal(), d.week_number());
                dates.push(d);
            }
            Err(e) => println!("{input:<18} error: {e}"),
        }
    }
    dates.sort();
    println!("earliest {} latest {}", dates[0], dates[dates.len() - 1]);
    let round_trip = dates.iter().all(|d| Date::from_ordinal(d.ordinal()) == *d);
    println!("round trip through day numbers: {round_trip}");
    let start = Date::new(2024, 1, 31).unwrap();
    for months in [1, 2, 11, 12, 13, -2, -11, -25] {
        println!("{start} {months:+} months = {}", start.add_months(months));
    }
    let (a, b) = (Date::new(2024, 12, 20).unwrap(), Date::new(2025, 1, 7).unwrap());
    println!("{a:#} to {b:#}: {} days, {} working days", b - a, a.working_days_until(b));
    let weekend: Vec<String> = a.until(b).filter(|d| d.weekday() == Weekday::Sun).map(|d| d.to_string()).collect();
    println!("sundays: {}", weekend.join(", "));
    println!("{}", (a + 12).max(b) == b);
    let leap: Vec<i32> = (1896..=1912).chain(1996..=2004).filter(|y| is_leap(*y)).collect();
    println!("leap years: {leap:?}");
    println!("{}", Date::new(1900, 2, 29).unwrap_err());
    println!("{:?}", "1-2".parse::<Date>());
}
