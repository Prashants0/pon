//! Ways to make one value of many. An aggregator is fed values and asked at the end; pairs of them work side by side.

pub trait Aggregate: Clone {
    type Output;
    fn feed(&mut self, value: f64);
    /// `None` when nothing was fed.
    fn finish(self) -> Option<Self::Output>;
}

#[derive(Clone, Default)]
pub struct Count(u32);
#[derive(Clone, Default)]
pub struct Sum(Option<f64>);
#[derive(Clone, Default)]
pub struct Mean {
    sum: f64,
    count: u32,
}
#[derive(Clone, Default)]
pub struct Min(Option<f64>);
#[derive(Clone, Default)]
pub struct Max(Option<f64>);
#[derive(Clone, Default)]
pub struct First(Option<f64>);
#[derive(Clone, Default)]
pub struct Last(Option<f64>);
/// The standard deviation of the values, by Welford's way.
#[derive(Clone, Default)]
pub struct Spread {
    count: u32,
    mean: f64,
    squares: f64,
}
#[derive(Clone)]
pub struct Percentile {
    percent: u8,
    values: Vec<f64>,
}

impl Percentile {
    pub fn new(percent: u8) -> Self {
        assert!(percent <= 100, "{percent} is more than all");
        Percentile { percent, values: Vec::new() }
    }
}

impl Aggregate for Count {
    type Output = u32;
    fn feed(&mut self, _: f64) {
        self.0 += 1;
    }
    fn finish(self) -> Option<u32> {
        (self.0 > 0).then_some(self.0)
    }
}

impl Aggregate for Mean {
    type Output = f64;
    fn feed(&mut self, value: f64) {
        self.sum += value;
        self.count += 1;
    }
    fn finish(self) -> Option<f64> {
        if self.count == 0 { None } else { Some(self.sum / self.count as f64) }
    }
}

macro_rules! folding {
    ($($name:ident: |$old:ident, $new:ident| $join:expr;)*) => {$(
        impl Aggregate for $name {
            type Output = f64;
            fn feed(&mut self, $new: f64) {
                self.0 = Some(match self.0 {
                    Some($old) => $join,
                    None => $new,
                });
            }
            fn finish(self) -> Option<f64> {
                self.0
            }
        }
    )*};
}

folding! {
    Sum: |old, new| old + new;
    Min: |old, new| old.min(new);
    Max: |old, new| old.max(new);
    First: |old, _new| old;
    Last: |_old, new| new;
}

impl Aggregate for Spread {
    type Output = f64;
    fn feed(&mut self, value: f64) {
        self.count += 1;
        let delta = value - self.mean;
        self.mean += delta / self.count as f64;
        self.squares += delta * (value - self.mean);
    }
    fn finish(self) -> Option<f64> {
        match self.count {
            0 => None,
            n => Some((self.squares / n as f64).sqrt()),
        }
    }
}

impl Aggregate for Percentile {
    type Output = f64;
    fn feed(&mut self, value: f64) {
        self.values.push(value);
    }
    fn finish(mut self) -> Option<f64> {
        self.values.sort_by(f64::total_cmp);
        let last = self.values.len().checked_sub(1)?;
        // Between the two nearest values, in proportion.
        let place = last as f64 * self.percent as f64 / 100.0;
        let (low, high) = (place.floor() as usize, place.ceil() as usize);
        Some(self.values[low] + (self.values[high] - self.values[low]) * (place - low as f64))
    }
}

impl<A: Aggregate, B: Aggregate> Aggregate for (A, B) {
    type Output = (A::Output, B::Output);
    fn feed(&mut self, value: f64) {
        self.0.feed(value);
        self.1.feed(value);
    }
    fn finish(self) -> Option<Self::Output> {
        Some((self.0.finish()?, self.1.finish()?))
    }
}
