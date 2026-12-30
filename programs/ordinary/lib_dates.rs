use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, AddAssign, Sub, RangeInclusive};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Date { year: i32, month: u8, day: u8 }

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
enum Weekday { Mon = 1, Tue, Wed, Thu, Fri, Sat, Sun }
impl TryFrom<u8> for Weekday {
    type Error = String;
    fn try_from(n: u8) -> Result<Self, String> {
        use Weekday::*;
        [Mon, Tue, Wed, Thu, Fri, Sat, Sun].get(n.wrapping_sub(1) as usize).copied().ok_or_else(|| format!("{n} is no weekday"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum DateError { Format, Number(std::num::ParseIntError), Range { field: &'static str, value: u32, allowed: RangeInclusive<u32> } }
impl From<std::num::ParseIntError> for DateError { fn from(e: std::num::ParseIntError) -> Self { DateError::Number(e) } }
impl fmt::Display for DateError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            DateError::Format => f.write_str("expected YYYY-MM-DD"),
            DateError::Number(e) => write!(f, "bad number: {e}"),
            DateError::Range { field, value, allowed } => write!(f, "{field} {value} not in {}..={}", allowed.start(), allowed.end()),
        }
    }
}
impl std::error::Error for DateError { fn source(&self) -> Option<&(dyn std::error::Error + 'static)> { if let DateError::Number(e) = self { Some(e) } else { None } } }

const fn is_leap(y: i32) -> bool { y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) }
const DAYS: [u8; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
fn days_in(year: i32, month: u8) -> u8 { DAYS[month as usize - 1] + (month == 2 && is_leap(year)) as u8 }

impl Date {
    fn new(year: i32, month: u8, day: u8) -> Result<Date, DateError> {
        let check = |field, value: u8, allowed: RangeInclusive<u32>| if allowed.contains(&(value as u32)) { Ok(()) } else { Err(DateError::Range { field, value: value.into(), allowed }) };
        check("month", month, 1..=12)?;
        check("day", day, 1..=days_in(year, month).into())?;
        Ok(Date { year, month, day })
    }
    /// Days since 1970-01-01.
    fn to_days(self) -> i64 {
        let y = if self.month <= 2 { self.year - 1 } else { self.year } as i64;
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let mp = (self.month as i64 + 9) % 12;
        let doy = (153 * mp + 2) / 5 + self.day as i64 - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    }
    fn from_days(z: i64) -> Date {
        let z = z + 719_468;
        let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        Date { year: (yoe + era * 400 + i64::from(month <= 2)) as i32, month, day: (doy - (153 * mp + 2) / 5 + 1) as u8 }
    }
    fn weekday(self) -> Weekday { Weekday::try_from((self.to_days() + 3).rem_euclid(7) as u8 + 1).expect("1 to 7") }
    fn add_months(self, n: i32) -> Date {
        let m = self.year * 12 + self.month as i32 - 1 + n;
        let (year, month) = (m.div_euclid(12), m.rem_euclid(12) as u8 + 1);
        Date { year, month, day: self.day.min(days_in(year, month)) }
    }
    fn iter_to(self, end: Date) -> impl DoubleEndedIterator<Item = Date> { (self.to_days()..=end.to_days()).map(Date::from_days) }
}
impl fmt::Display for Date { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { if f.alternate() { write!(f, "{:?} {}.{}.{}", self.weekday(), self.day, self.month, self.year) } else { write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day) } } }
impl std::str::FromStr for Date {
    type Err = DateError;
    fn from_str(s: &str) -> Result<Date, DateError> {
        let parts: Vec<&str> = s.splitn(3, '-').collect();
        let [y, m, d] = parts[..] else { return Err(DateError::Format) };
        Date::new(y.parse()?, m.parse()?, d.parse()?)
    }
}
impl Add<i64> for Date { type Output = Date; fn add(self, n: i64) -> Date { Date::from_days(self.to_days() + n) } }
impl AddAssign<i64> for Date { fn add_assign(&mut self, n: i64) { *self = *self + n } }
impl Sub for Date { type Output = i64; fn sub(self, o: Date) -> i64 { self.to_days() - o.to_days() } }

fn pretty(d: Duration) -> String {
    let s = d.as_secs();
    let parts = [(s / 86_400, "d"), (s / 3600 % 24, "h"), (s / 60 % 60, "m"), (s % 60, "s"), (d.subsec_millis() as u64, "ms")];
    let text: Vec<String> = parts.iter().filter(|p| p.0 > 0).map(|(n, u)| format!("{n}{u}")).collect();
    if text.is_empty() { "0s".into() } else { text.join(" ") }
}
fn calendar(year: i32, month: u8) {
    let first = Date { year, month, day: 1 };
    println!("{:^20}", format!("{month:02}/{year}"));
    println!("Mo Tu We Th Fr Sa Su");
    let pad = first.weekday() as usize - 1;
    let cells: Vec<String> = std::iter::repeat_n("  ".to_string(), pad).chain((1..=days_in(year, month)).map(|d| format!("{d:>2}"))).collect();
    for week in cells.chunks(7) { println!("{}", week.join(" ").trim_end()); }
}

fn main() {
    let d: Date = "2024-02-29".parse().unwrap();
    println!("{d} {d:#} {}", d.to_days());
    println!("{} {} {}", d.add_months(12), d.add_months(-3), d + 366);
    for bad in ["2023-02-29", "2023-13-01", "2023-1x-01", "2023/01/01", "2023-01", "-5-1-1"] {
        match bad.parse::<Date>() { Ok(d) => println!("{bad} -> {d}"), Err(e) => { let s = std::error::Error::source(&e).map(|s| s.to_string()); println!("{bad}: {e} {s:?}") } }
    }
    calendar(2024, 9);
    let friday13: Vec<String> = Date::new(2025, 1, 1).unwrap().iter_to(Date::new(2026, 12, 31).unwrap()).filter(|d| d.day == 13 && d.weekday() == Weekday::Fri).map(|d| d.to_string()).collect();
    println!("{friday13:?}");
    let mut x = Date::new(1999, 12, 31).unwrap(); x += 1; println!("{x} {} {:?}", x - "1970-01-01".parse::<Date>().unwrap(), x.cmp(&d));
    println!("{:?} {:?}", Weekday::try_from(8), Date::new(2000, 1, 0));
    println!("{}", (-200_000..200_000).step_by(37).all(|n| Date::from_days(n).to_days() == n));
    for d in [Duration::from_millis(93_784_005), Duration::ZERO, Duration::new(59, 999_999_999), Duration::from_secs_f64(1.5) * 3, Duration::from_mins(90)] { println!("{} = {:?} = {:.1?}", pretty(d), d, d); }
    let (a, b) = (Duration::from_secs(5), Duration::from_micros(5_000_001));
    println!("{:?} {:?} {:?} {:?} {:?}", a.checked_sub(b), a.abs_diff(b), b.saturating_sub(a), a.mul_f32(0.3), b / 7);
    println!("{}", match a.partial_cmp(&b) { Some(Ordering::Less) => "less", _ => "not less" });
    println!("{:?}", d.iter_to(d + 3).rev().map(|d| format!("{d:#}")).collect::<Vec<_>>());
}
