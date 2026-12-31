use crate::agg::Aggregate;
use crate::reading::{Reading, Stamp};

/// What an empty bucket between full ones gives.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fill {
    /// The bucket is there, without a value.
    Gap,
    /// The bucket is left out.
    Skip,
    /// The last reading before it stands in.
    Forward,
    With(f64),
}

/// The readings of one sensor, in the order of time.
pub struct Series {
    points: Vec<(Stamp, f64)>,
}

impl Series {
    pub fn of(readings: &[Reading<'_>], sensor: &str) -> Series {
        let mut points: Vec<(Stamp, f64)> = readings.iter().filter(|r| r.sensor == sensor).map(|r| (r.at, r.value)).collect();
        points.sort_by_key(|p| p.0);
        Series { points }
    }
    pub fn len(&self) -> usize {
        self.points.len()
    }
    pub fn until(&self, end: Stamp) -> Series {
        Series { points: self.points[..self.points.partition_point(|p| p.0 < end)].to_vec() }
    }
    /// Buckets of `every` seconds from the first reading's bucket to the last one's.
    pub fn resample<A: Aggregate>(&self, every: u64, fill: Fill, agg: A) -> Buckets<'_, A> {
        assert!(every > 0, "buckets need a length");
        let start = self.points.first().map_or(0, |p| p.0.0 / every * every);
        Buckets { rest: &self.points, next: start, every, fill, fresh: agg, carried: None }
    }
}

pub struct Buckets<'a, A> {
    rest: &'a [(Stamp, f64)],
    next: u64,
    every: u64,
    fill: Fill,
    fresh: A,
    carried: Option<f64>,
}

impl<A: Aggregate> Iterator for Buckets<'_, A>
where
    A::Output: FromFill,
{
    type Item = (Stamp, Option<A::Output>);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if self.rest.is_empty() {
                return None;
            }
            let (start, end) = (self.next, self.next + self.every);
            self.next = end;
            let inside = self.rest.partition_point(|p| p.0.0 < end);
            let (now, later) = self.rest.split_at(inside);
            self.rest = later;
            let mut agg = self.fresh.clone();
            for &(_, value) in now {
                agg.feed(value);
            }
            if let Some(&(_, last)) = now.last() {
                self.carried = Some(last);
            }
            let value = match (agg.finish(), self.fill) {
                (Some(v), _) => Some(v),
                (None, Fill::Skip) => continue,
                (None, Fill::Gap) => None,
                (None, Fill::Forward) => self.carried.and_then(|c| {
                    let mut agg = self.fresh.clone();
                    agg.feed(c);
                    agg.finish()
                }),
                (None, Fill::With(v)) => A::Output::from_fill(v),
            };
            return Some((Stamp(start), value));
        }
    }
}

/// What a bucket filled with a constant shows, for each kind of result.
pub trait FromFill: Sized {
    fn from_fill(value: f64) -> Option<Self>;
}

impl FromFill for f64 {
    fn from_fill(value: f64) -> Option<f64> {
        Some(value)
    }
}

impl FromFill for u32 {
    fn from_fill(_: f64) -> Option<u32> {
        Some(0)
    }
}

impl<A: FromFill, B: FromFill> FromFill for (A, B) {
    fn from_fill(value: f64) -> Option<(A, B)> {
        Some((A::from_fill(value)?, B::from_fill(value)?))
    }
}
