//! Cron expressions: parsing five fields with lists, ranges, steps and names, and finding the next run times.
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct DateTime {
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => panic!("month {month} does not exist"),
    }
}

impl DateTime {
    const fn new(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> Self {
        DateTime { year, month, day, hour, minute }
    }

    /// 0 = Sunday. Zeller-like formula by Tomohiko Sakamoto.
    fn weekday(&self) -> u32 {
        const OFFSETS: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let y = if self.month < 3 { self.year - 1 } else { self.year };
        (y + y / 4 - y / 100 + y / 400 + OFFSETS[self.month as usize - 1] + self.day as i32).rem_euclid(7) as u32
    }

    fn next_day(self) -> DateTime {
        let mut next = DateTime { hour: 0, minute: 0, ..self };
        next.day += 1;
        if next.day > days_in_month(next.year, next.month) {
            next.day = 1;
            next.month += 1;
            if next.month > 12 {
                next.month = 1;
                next.year += 1;
            }
        }
        next
    }

    fn next_minute(self) -> DateTime {
        if self.minute < 59 {
            DateTime { minute: self.minute + 1, ..self }
        } else if self.hour < 23 {
            DateTime { hour: self.hour + 1, minute: 0, ..self }
        } else {
            self.next_day()
        }
    }

    /// Minutes since the start of year 2000, for differences.
    fn minutes(&self) -> i64 {
        let days_before_year: i64 = (2000..self.year).map(|y| if is_leap(y) { 366 } else { 365 }).sum();
        let days_before_month: i64 = (1..self.month).map(|m| days_in_month(self.year, m) as i64).sum();
        ((days_before_year + days_before_month + self.day as i64 - 1) * 24 + self.hour as i64) * 60 + self.minute as i64
    }
}

impl fmt::Display for DateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        write!(f, "{} {:04}-{:02}-{:02} {:02}:{:02}", DAYS[self.weekday() as usize], self.year, self.month, self.day, self.hour, self.minute)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum CronError {
    FieldCount(usize),
    BadValue { field: &'static str, text: String },
    OutOfRange { field: &'static str, value: u32, min: u32, max: u32 },
    ZeroStep(&'static str),
    Backwards { field: &'static str, from: u32, to: u32 },
}

impl fmt::Display for CronError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FieldCount(n) => write!(f, "expected 5 fields, found {n}"),
            Self::BadValue { field, text } => write!(f, "{field}: cannot read `{text}`"),
            Self::OutOfRange { field, value, min, max } => write!(f, "{field}: {value} is not in {min}..={max}"),
            Self::ZeroStep(field) => write!(f, "{field}: the step must not be 0"),
            Self::Backwards { field, from, to } => write!(f, "{field}: range {from}-{to} runs backwards"),
        }
    }
}

/// One field as a bit mask: bit `n` is set if value `n` matches.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Field {
    mask: u64,
    any: bool,
}

impl fmt::Debug for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.any {
            return f.write_str("*");
        }
        f.debug_list().entries((0..64).filter(|bit| self.mask >> bit & 1 == 1)).finish()
    }
}

struct FieldSpec {
    name: &'static str,
    min: u32,
    max: u32,
    names: &'static [&'static str],
}

const SPECS: [FieldSpec; 5] = [
    FieldSpec { name: "minute", min: 0, max: 59, names: &[] },
    FieldSpec { name: "hour", min: 0, max: 23, names: &[] },
    FieldSpec { name: "day", min: 1, max: 31, names: &[] },
    FieldSpec { name: "month", min: 1, max: 12, names: &["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"] },
    FieldSpec { name: "weekday", min: 0, max: 6, names: &["sun", "mon", "tue", "wed", "thu", "fri", "sat"] },
];

impl FieldSpec {
    fn value(&self, text: &str) -> Result<u32, CronError> {
        let lower = text.to_ascii_lowercase();
        let value = match self.names.iter().position(|name| *name == lower) {
            Some(index) => index as u32 + self.min,
            None => text.parse().map_err(|_| CronError::BadValue { field: self.name, text: text.to_string() })?,
        };
        // Sunday may also be written as 7.
        let value = if self.name == "weekday" && value == 7 { 0 } else { value };
        if (self.min..=self.max).contains(&value) {
            Ok(value)
        } else {
            Err(CronError::OutOfRange { field: self.name, value, min: self.min, max: self.max })
        }
    }

    fn parse(&self, text: &str) -> Result<Field, CronError> {
        let mut mask = 0u64;
        for part in text.split(',') {
            let (range, step) = match part.split_once('/') {
                Some((range, step)) => {
                    let step: u32 = step.parse().map_err(|_| CronError::BadValue { field: self.name, text: part.to_string() })?;
                    if step == 0 {
                        return Err(CronError::ZeroStep(self.name));
                    }
                    (range, step)
                }
                None => (part, 1),
            };
            let (from, to) = if range == "*" {
                (self.min, self.max)
            } else if let Some((from, to)) = range.split_once('-') {
                (self.value(from)?, self.value(to)?)
            } else {
                let single = self.value(range)?;
                (single, if part.contains('/') { self.max } else { single })
            };
            if from > to {
                return Err(CronError::Backwards { field: self.name, from, to });
            }
            for value in (from..=to).step_by(step as usize) {
                mask |= 1 << value;
            }
        }
        Ok(Field { mask, any: text == "*" })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Schedule {
    minute: Field,
    hour: Field,
    day: Field,
    month: Field,
    weekday: Field,
}

impl std::str::FromStr for Schedule {
    type Err = CronError;

    fn from_str(text: &str) -> Result<Self, CronError> {
        let text = match text.trim() {
            "@hourly" => "0 * * * *",
            "@daily" => "0 0 * * *",
            "@weekly" => "0 0 * * 0",
            "@monthly" => "0 0 1 * *",
            "@yearly" => "0 0 1 1 *",
            other => other,
        };
        let parts: Vec<&str> = text.split_whitespace().collect();
        let [minute, hour, day, month, weekday] = parts[..] else {
            return Err(CronError::FieldCount(parts.len()));
        };
        Ok(Schedule {
            minute: SPECS[0].parse(minute)?,
            hour: SPECS[1].parse(hour)?,
            day: SPECS[2].parse(day)?,
            month: SPECS[3].parse(month)?,
            weekday: SPECS[4].parse(weekday)?,
        })
    }
}

impl Schedule {
    fn day_matches(&self, t: &DateTime) -> bool {
        let by_day = self.day.mask >> t.day & 1 == 1;
        let by_weekday = self.weekday.mask >> t.weekday() & 1 == 1;
        // As in cron: if both are restricted, either may match.
        match (self.day.any, self.weekday.any) {
            (false, false) => by_day || by_weekday,
            _ => by_day && by_weekday,
        }
    }

    fn matches(&self, t: &DateTime) -> bool {
        self.month.mask >> t.month & 1 == 1 && self.day_matches(t) && self.hour.mask >> t.hour & 1 == 1 && self.minute.mask >> t.minute & 1 == 1
    }

    /// The first matching time after `from`, looking at most eight years ahead.
    fn next_after(&self, from: DateTime) -> Option<DateTime> {
        let mut t = from.next_minute();
        while t.year <= from.year + 8 {
            if self.month.mask >> t.month & 1 == 0 || !self.day_matches(&t) {
                t = t.next_day();
            } else if self.matches(&t) {
                return Some(t);
            } else {
                t = t.next_minute();
            }
        }
        None
    }

    fn upcoming(&self, from: DateTime) -> impl Iterator<Item = DateTime> + '_ {
        std::iter::successors(self.next_after(from), move |&t| self.next_after(t))
    }
}

fn main() {
    let now = DateTime::new(2026, 12, 30, 22, 47);
    println!("now: {now}");
    let jobs = [
        ("*/15 * * * *", "every quarter of an hour"),
        ("0 3 * * *", "nightly backup"),
        ("30 8 * * mon-fri", "weekday mornings"),
        ("0 0 1 * *", "first of the month"),
        ("0 12 29 feb *", "leap day lunch"),
        ("5,35 9-17/4 * * *", "office hours"),
        ("0 18 13 * fri", "the 13th or any Friday"),
        ("@weekly", "weekly"),
        ("59 23 31 12 *", "new year's eve"),
        ("0 0 31 4 *", "a day that never comes"),
        ("0 9 1-7 jan,jul SUN", "first week or Sundays, twice a year"),
    ];
    for (expression, label) in jobs {
        let schedule: Schedule = expression.parse().unwrap_or_else(|e| panic!("{expression}: {e}"));
        let next: Vec<DateTime> = schedule.upcoming(now).take(3).collect();
        println!("{expression:<22} {label}");
        match next.first() {
            None => println!("    never"),
            Some(first) => {
                let wait = first.minutes() - now.minutes();
                println!("    in {}d {}h {}m: {}", wait / 1440, wait / 60 % 24, wait % 60, next.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(" | "));
            }
        }
    }
    let schedule: Schedule = "0,30 6-8 * 3 1-5".parse().unwrap();
    println!("{schedule:?}");
    let in_march = schedule.upcoming(now).take_while(|t| t.year == 2027).count();
    println!("runs in 2027: {in_march}");
    for bad in ["* * * *", "60 * * * *", "* 24 * * *", "*/0 * * * *", "5-1 * * * *", "* * * foo *", "* * 0 * *", "1,,2 * * * *", "* * * * 8", "@reboot"] {
        println!("{bad:<14} -> {}", bad.parse::<Schedule>().map(|_| "ok".to_string()).unwrap_or_else(|e| e.to_string()));
    }
    let checks = [(2024, 2, 29), (2000, 1, 1), (2026, 12, 30), (1999, 12, 31), (2100, 3, 1)];
    for (year, month, day) in checks {
        let date = DateTime::new(year, month, day, 0, 0);
        println!("{date}; next day {}", date.next_day());
    }
    assert_eq!("0 0 * * 7".parse::<Schedule>(), "0 0 * * sun".parse::<Schedule>());
    println!("{}", days_in_month(2026, 13));
}
