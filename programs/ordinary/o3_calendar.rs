//! Meeting calendar: half-open time intervals, merging, free slots, room assignment and conflicts.
use std::collections::{BTreeMap, BinaryHeap};
use std::cmp::Reverse;
use std::fmt;
use std::str::FromStr;

/// Minutes since midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Time(u16);

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

impl FromStr for Time {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (h, m) = s.split_once(':').ok_or_else(|| format!("{s:?}: expected HH:MM"))?;
        let h: u16 = h.parse().map_err(|_| format!("{s:?}: bad hour"))?;
        let m: u16 = m.parse().map_err(|_| format!("{s:?}: bad minute"))?;
        if h > 24 || m > 59 || (h == 24 && m != 0) {
            return Err(format!("{s:?}: out of range"));
        }
        Ok(Time(h * 60 + m))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Span {
    start: Time,
    end: Time,
}

impl Span {
    fn new(start: Time, end: Time) -> Option<Span> {
        (start < end).then_some(Span { start, end })
    }

    fn minutes(&self) -> u16 {
        self.end.0 - self.start.0
    }

    fn overlaps(&self, other: &Span) -> bool {
        self.start < other.end && other.start < self.end
    }

    fn intersection(&self, other: &Span) -> Option<Span> {
        Span::new(self.start.max(other.start), self.end.min(other.end))
    }
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.start, self.end)
    }
}

impl FromStr for Span {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (a, b) = s.split_once('-').ok_or_else(|| format!("{s:?}: expected START-END"))?;
        Span::new(a.trim().parse()?, b.trim().parse()?).ok_or_else(|| format!("{s:?}: ends before it starts"))
    }
}

#[derive(Debug, Clone)]
struct Meeting {
    title: String,
    span: Span,
    people: Vec<String>,
}

impl FromStr for Meeting {
    type Err = String;
    /// `09:00-10:30 Title words | ann, bob`
    fn from_str(line: &str) -> Result<Self, Self::Err> {
        let (when, rest) = line.trim().split_once(' ').ok_or("missing title")?;
        let (title, people) = rest.split_once('|').unwrap_or((rest, ""));
        let people: Vec<String> = people.split(',').map(str::trim).filter(|p| !p.is_empty()).map(String::from).collect();
        Ok(Meeting { title: title.trim().to_string(), span: when.parse()?, people })
    }
}

fn merge(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort();
    let mut merged: Vec<Span> = Vec::with_capacity(spans.len());
    for span in spans {
        match merged.last_mut() {
            Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
            _ => merged.push(span),
        }
    }
    merged
}

fn free_slots(busy: &[Span], day: Span, at_least: u16) -> Vec<Span> {
    let mut free = Vec::new();
    let mut cursor = day.start;
    for span in busy.iter().filter_map(|s| s.intersection(&day)) {
        if let Some(gap) = Span::new(cursor, span.start) {
            free.push(gap);
        }
        cursor = cursor.max(span.end);
    }
    free.extend(Span::new(cursor, day.end));
    free.retain(|s| s.minutes() >= at_least);
    free
}

/// Gives every meeting a room so that no room is used twice at once; returns the room per meeting.
fn assign_rooms(meetings: &[Meeting]) -> (Vec<usize>, usize) {
    let mut order: Vec<usize> = (0..meetings.len()).collect();
    order.sort_by_key(|&i| (meetings[i].span.start, meetings[i].span.end));
    let mut rooms = vec![0; meetings.len()];
    let mut in_use: BinaryHeap<Reverse<(Time, usize)>> = BinaryHeap::new();
    let mut free_rooms: BinaryHeap<Reverse<usize>> = BinaryHeap::new();
    let mut count = 0;
    for i in order {
        while let Some(&Reverse((end, room))) = in_use.peek() {
            if end > meetings[i].span.start {
                break;
            }
            in_use.pop();
            free_rooms.push(Reverse(room));
        }
        let room = free_rooms.pop().map(|Reverse(r)| r).unwrap_or_else(|| {
            count += 1;
            count - 1
        });
        rooms[i] = room;
        in_use.push(Reverse((meetings[i].span.end, room)));
    }
    (rooms, count)
}

fn conflicts(meetings: &[Meeting]) -> Vec<(String, &str, &str, Span)> {
    let mut found = Vec::new();
    for (i, a) in meetings.iter().enumerate() {
        for b in &meetings[i + 1..] {
            let Some(overlap) = a.span.intersection(&b.span) else { continue };
            for person in a.people.iter().filter(|p| b.people.contains(p)) {
                found.push((person.clone(), a.title.as_str(), b.title.as_str(), overlap));
            }
        }
    }
    found.sort();
    found
}

const DAY: &str = "
09:00-09:30 Stand-up | ann, bob, cy, dee
09:15-10:45 Design review | ann, eve
10:00-11:00 Customer call | bob, eve
11:00-12:00 Planning | ann, bob, cy
11:30-12:15 Interview | dee, eve
13:00-14:30 Workshop | cy, dee
13:00-13:30 One to one | ann, bob
14:30-15:00 Retro | ann, bob, cy, dee, eve
16:00-17:45 Deep work | cy
";

fn main() {
    let meetings: Vec<Meeting> = DAY.lines().filter(|l| !l.trim().is_empty()).map(|l| l.parse().unwrap()).collect();
    let day: Span = "08:30-18:00".parse().unwrap();
    let all: Vec<Span> = meetings.iter().map(|m| m.span).collect();
    let merged = merge(all.clone());
    println!("busy blocks: {}", merged.iter().map(Span::to_string).collect::<Vec<_>>().join(", "));
    let booked: u32 = all.iter().map(|s| u32::from(s.minutes())).sum();
    let covered: u32 = merged.iter().map(|s| s.minutes() as u32).sum();
    println!("{booked} minutes booked over {covered} minutes of the day");

    let mut by_person: BTreeMap<&str, Vec<Span>> = BTreeMap::new();
    for meeting in &meetings {
        for person in &meeting.people {
            by_person.entry(person).or_default().push(meeting.span);
        }
    }
    for (person, spans) in &by_person {
        let busy = merge(spans.clone());
        let free = free_slots(&busy, day, 45);
        let longest = free.iter().max_by_key(|s| s.minutes()).unwrap();
        println!(
            "{person:<4} {:>3} min in {} meetings; free >=45min: {}; longest {longest} ({}h{:02})",
            busy.iter().map(|s| s.minutes()).sum::<u16>(),
            spans.len(),
            free.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(" "),
            longest.minutes() / 60,
            longest.minutes() % 60
        );
    }
    let everyone: Vec<Span> = merge(by_person.values().flatten().copied().collect());
    println!("all free: {:?}", free_slots(&everyone, day, 30).iter().map(|s| format!("{s}")).collect::<Vec<_>>());

    let (rooms, count) = assign_rooms(&meetings);
    println!("{count} rooms are enough:");
    for room in 0..count {
        let here: Vec<String> = meetings.iter().zip(&rooms).filter(|(_, r)| **r == room).map(|(m, _)| format!("{} {}", m.span, m.title)).collect();
        println!("  room {}: {}", (b'A' + room as u8) as char, here.join("; "));
    }
    for (i, a) in meetings.iter().enumerate() {
        for (j, b) in meetings.iter().enumerate().skip(i + 1) {
            assert!(rooms[i] != rooms[j] || !a.span.overlaps(&b.span), "{} and {} share a room", a.title, b.title);
        }
    }
    println!("conflicts:");
    for (person, a, b, overlap) in conflicts(&meetings) {
        println!("  {person}: {a:?} and {b:?} overlap {overlap} ({} min)", overlap.minutes());
    }
    for bad in ["9-10 x", "09:00-08:00 Backwards", "25:00-26:00 Late", "10:60-11:00 Odd", "10:00-11:00", "ab:cd-11:00 t", "24:00-24:00 Zero"] {
        match bad.parse::<Meeting>() {
            Ok(m) => println!("{bad:?} -> {m:?}"),
            Err(e) => println!("{bad:?} -> error: {e}"),
        }
    }
    let late: Span = "23:00-24:00".parse().unwrap();
    println!("{late} lasts {} minutes; overlaps day: {}", late.minutes(), late.overlaps(&day));
}
