// Intervals over any ordered type: merging, gaps, intersections and a booking calendar that uses them.
use std::fmt::{self, Debug, Display};

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Interval<T> {
    start: T,
    end: T,
}

impl<T: Ord + Copy> Interval<T> {
    /// `start..end`, the end not included; `None` if nothing is in it.
    pub fn new(start: T, end: T) -> Option<Self> {
        (start < end).then_some(Interval { start, end })
    }
    pub fn contains(&self, point: T) -> bool {
        self.start <= point && point < self.end
    }
    pub fn overlaps(&self, other: &Self) -> bool {
        self.start < other.end && other.start < self.end
    }
    pub fn touches(&self, other: &Self) -> bool {
        self.start <= other.end && other.start <= self.end
    }
    pub fn intersection(&self, other: &Self) -> Option<Self> {
        Interval::new(self.start.max(other.start), self.end.min(other.end))
    }
    pub fn hull(&self, other: &Self) -> Self {
        Interval { start: self.start.min(other.start), end: self.end.max(other.end) }
    }
}

impl<T: Display> Display for Interval<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}, {})", self.start, self.end)
    }
}

impl<T: Debug> Debug for Interval<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}..{:?}", self.start, self.end)
    }
}

/// Intervals that do not touch each other, in order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct IntervalSet<T> {
    parts: Vec<Interval<T>>,
}

impl<T: Ord + Copy> IntervalSet<T> {
    pub fn new() -> Self {
        IntervalSet { parts: Vec::new() }
    }

    pub fn insert(&mut self, new: Interval<T>) {
        let first = self.parts.partition_point(|p| p.end < new.start);
        let last = self.parts.partition_point(|p| p.start <= new.end);
        let merged = self.parts[first..last].iter().fold(new, |acc, p| acc.hull(p));
        self.parts.splice(first..last, [merged]);
    }

    pub fn remove(&mut self, gone: Interval<T>) {
        let mut out = Vec::with_capacity(self.parts.len() + 1);
        for part in &self.parts {
            if !part.overlaps(&gone) {
                out.push(*part);
                continue;
            }
            out.extend(Interval::new(part.start, gone.start));
            out.extend(Interval::new(gone.end, part.end));
        }
        self.parts = out;
    }

    pub fn contains(&self, point: T) -> bool {
        let i = self.parts.partition_point(|p| p.end <= point);
        self.parts.get(i).is_some_and(|p| p.contains(point))
    }

    pub fn iter(&self) -> impl Iterator<Item = &Interval<T>> + '_ {
        self.parts.iter()
    }

    /// What lies between the parts, inside `within`.
    pub fn gaps(&self, within: Interval<T>) -> impl Iterator<Item = Interval<T>> + '_ {
        let starts = std::iter::once(within.start).chain(self.parts.iter().map(|p| p.end));
        let ends = self.parts.iter().map(|p| p.start).chain(std::iter::once(within.end));
        starts.zip(ends).filter_map(move |(s, e)| Interval::new(s.max(within.start), e.min(within.end)))
    }

    pub fn intersect(&self, other: &Self) -> Self {
        let mut parts = Vec::new();
        let (mut i, mut j) = (0, 0);
        while let (Some(a), Some(b)) = (self.parts.get(i), other.parts.get(j)) {
            parts.extend(a.intersection(b));
            if a.end < b.end { i += 1 } else { j += 1 }
        }
        IntervalSet { parts }
    }
}

impl<T: Ord + Copy> FromIterator<Interval<T>> for IntervalSet<T> {
    fn from_iter<I: IntoIterator<Item = Interval<T>>>(iter: I) -> Self {
        let mut set = IntervalSet::new();
        for interval in iter {
            set.insert(interval);
        }
        set
    }
}

impl<T: Display> Display for IntervalSet<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.parts.is_empty() {
            return f.write_str("(nothing)");
        }
        for (i, part) in self.parts.iter().enumerate() {
            if i > 0 {
                f.write_str(" ")?;
            }
            write!(f, "{part}")?;
        }
        Ok(())
    }
}

/// Minutes since midnight, shown as a time.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
struct Time(u16);

impl Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

impl std::str::FromStr for Time {
    type Err = String;
    fn from_str(s: &str) -> Result<Time, String> {
        let (h, m) = s.split_once(':').ok_or_else(|| format!("`{s}` has no `:`"))?;
        match (h.parse::<u16>(), m.parse::<u16>()) {
            (Ok(h), Ok(m)) if h < 24 && m < 60 => Ok(Time(h * 60 + m)),
            (Ok(24), Ok(0)) => Ok(Time(24 * 60)),
            _ => Err(format!("`{s}` is no time of day")),
        }
    }
}

fn span(text: &str) -> Result<Interval<Time>, String> {
    let (from, to) = text.split_once('-').ok_or_else(|| format!("`{text}` is no span; write 09:00-10:30"))?;
    let (from, to): (Time, Time) = (from.trim().parse()?, to.trim().parse()?);
    Interval::new(from, to).ok_or_else(|| format!("`{text}` ends before it begins"))
}

fn minutes(set: &IntervalSet<Time>) -> u32 {
    set.iter().map(|p| (p.end.0 - p.start.0) as u32).sum()
}

fn main() -> Result<(), String> {
    let numbers: IntervalSet<i32> = [(5, 8), (1, 3), (10, 12), (2, 4), (8, 9), (20, 25), (-3, -1)].into_iter().filter_map(|(a, b)| Interval::new(a, b)).collect();
    println!("merged: {numbers}");
    println!("debug: {:?}", numbers.iter().collect::<Vec<_>>());
    let all = Interval::new(-5, 30).unwrap();
    println!("gaps in {all}: {}", numbers.gaps(all).map(|g| g.to_string()).collect::<Vec<_>>().join(" "));
    println!("contains: {:?}", [-3, -1, 0, 4, 9, 11, 25].map(|p| (p, numbers.contains(p))));
    let mut cut = numbers.clone();
    cut.remove(Interval::new(2, 6).unwrap());
    cut.remove(Interval::new(21, 22).unwrap());
    cut.remove(Interval::new(100, 200).unwrap());
    println!("after removing [2,6) and [21,22): {cut}");
    println!("both: {}", numbers.intersect(&cut));
    println!("empty: {:?} {:?} {}", Interval::new(3, 3), Interval::new('a', 'c').map(|i| i.contains('b')), IntervalSet::<u8>::new());
    let (a, b) = (Interval::new(1, 5).unwrap(), Interval::new(5, 9).unwrap());
    println!("{a} and {b}: overlap {} touch {} common {:?} hull {}", a.overlaps(&b), a.touches(&b), a.intersection(&b), a.hull(&b));

    let day = span("08:00-18:00")?;
    let mut rooms: Vec<(&str, IntervalSet<Time>)> = vec![("blue", IntervalSet::new()), ("green", IntervalSet::new())];
    let bookings = ["blue 09:00-10:30", "blue 10:30-11:00", "green 08:30-09:15", "blue 13:00-14:00", "green 09:00-12:00", "blue 13:30-15:45", "green 16:00-18:00", "red 10:00-11:00", "blue 12:00-11:00", "green 25:00-26:00", "blue noon"];
    for booking in bookings {
        let result = booking.split_once(' ').ok_or_else(|| "no room".to_string()).and_then(|(room, when)| {
            let when = span(when)?;
            let (_, taken) = rooms.iter_mut().find(|(name, _)| *name == room).ok_or_else(|| format!("no room `{room}`"))?;
            taken.insert(when);
            Ok(when)
        });
        if let Err(e) = result {
            println!("refused `{booking}`: {e}");
        }
    }
    for (name, taken) in &rooms {
        let free: Vec<String> = taken.gaps(day).map(|g| g.to_string()).collect();
        println!("{name:<5} taken {taken} ({} min); free {}", minutes(taken), free.join(" "));
    }
    let both_busy = rooms[0].1.intersect(&rooms[1].1);
    println!("both taken: {both_busy} ({} min)", minutes(&both_busy));
    let free_blue: IntervalSet<Time> = rooms[0].1.gaps(day).collect();
    let free_green: IntervalSet<Time> = rooms[1].1.gaps(day).collect();
    let both_free = free_blue.intersect(&free_green);
    let longest = both_free.iter().max_by_key(|p| p.end.0 - p.start.0);
    println!("both free: {both_free}; longest {}", longest.map_or("none".to_string(), |p| p.to_string()));
    span("18:00-08:00").map(|_| ())
}
