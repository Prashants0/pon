use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::{self, Debug};
use std::hash::Hash;
use std::iter::{self, FromIterator};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Summary { n: u64, mean: f64, m2: f64, min: f64, max: f64 }
impl Summary {
    fn push(&mut self, x: f64) {
        if self.n == 0 { (self.min, self.max) = (x, x) }
        self.n += 1;
        let d = x - self.mean;
        self.mean += d / self.n as f64;
        self.m2 += d * (x - self.mean);
        self.min = self.min.min(x);
        self.max = self.max.max(x);
    }
    fn variance(&self) -> Option<f64> { (self.n > 1).then(|| self.m2 / (self.n - 1) as f64) }
    fn merge(self, o: Summary) -> Summary {
        if self.n == 0 { return o }
        if o.n == 0 { return self }
        let n = self.n + o.n;
        let d = o.mean - self.mean;
        Summary { n, mean: self.mean + d * o.n as f64 / n as f64, m2: self.m2 + o.m2 + d * d * self.n as f64 * o.n as f64 / n as f64, min: f64::min(self.min, o.min), max: f64::max(self.max, o.max) }
    }
}
impl FromIterator<f64> for Summary { fn from_iter<I: IntoIterator<Item = f64>>(it: I) -> Self { let mut s = Summary::default(); it.into_iter().for_each(|x| s.push(x)); s } }
impl<'a> FromIterator<&'a f64> for Summary { fn from_iter<I: IntoIterator<Item = &'a f64>>(it: I) -> Self { it.into_iter().copied().collect() } }
impl Extend<f64> for Summary { fn extend<I: IntoIterator<Item = f64>>(&mut self, it: I) { for x in it { self.push(x) } } }
impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let p = f.precision().unwrap_or(3);
        write!(f, "n={} mean={:.p$} sd={} range={:.p$}..{:.p$}", self.n, self.mean, self.variance().map_or_else(|| "-".to_string(), |v| format!("{:.p$}", v.sqrt())), self.min, self.max)
    }
}

struct Lcg(u64);
impl Iterator for Lcg {
    type Item = u32;
    fn next(&mut self) -> Option<u32> { self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407); Some((self.0 >> 33) as u32) }
}
trait Stats: Iterator {
    fn median(self) -> Option<Self::Item> where Self: Sized, Self::Item: Ord + Clone { let mut v: Vec<_> = self.collect(); if v.is_empty() { return None } let m = v.len() / 2; Some(v.select_nth_unstable(m).1.clone()) }
    fn counts(self) -> HashMap<Self::Item, usize> where Self: Sized, Self::Item: Eq + Hash { self.fold(HashMap::new(), |mut m, x| { *m.entry(x).or_default() += 1; m }) }
    fn distinct(self) -> Box<dyn Iterator<Item = Self::Item>> where Self: Sized + 'static, Self::Item: Eq + Hash + Clone { let mut seen = HashSet::new(); Box::new(self.filter(move |x| seen.insert(x.clone()))) }
    fn pairs(self) -> Pairs<Self> where Self: Sized { Pairs { it: self, last: None } }
}
impl<I: Iterator> Stats for I {}
struct Pairs<I: Iterator> { it: I, last: Option<I::Item> }
impl<I: Iterator> Iterator for Pairs<I> where I::Item: Clone {
    type Item = (I::Item, I::Item);
    fn next(&mut self) -> Option<Self::Item> {
        let a = match self.last.take() { Some(a) => a, None => self.it.next()? };
        let b = self.it.next()?;
        self.last = Some(b.clone());
        Some((a, b))
    }
    fn size_hint(&self) -> (usize, Option<usize>) { let (lo, hi) = self.it.size_hint(); let less = self.last.is_none() as usize; (lo.saturating_sub(less), hi.map(|h| h.saturating_sub(less))) }
}
fn mode<T: Eq + Hash + Ord + Copy + Debug>(xs: &[T]) -> Vec<T> {
    let c = xs.iter().copied().counts();
    let top = c.values().copied().max().unwrap_or(0);
    let mut m: Vec<T> = c.into_iter().filter_map(|(k, n)| (n == top).then_some(k)).collect();
    m.sort();
    m
}
fn histogram(xs: &[f64], bins: usize) -> Vec<(f64, usize)> {
    let s: Summary = xs.iter().collect();
    let w = (s.max - s.min) / bins as f64;
    let mut out: Vec<(f64, usize)> = (0..bins).map(|i| (s.min + w * i as f64, 0)).collect();
    for x in xs { let i = (((x - s.min) / w) as usize).min(bins - 1); out[i].1 += 1; }
    out
}
fn correlation(xy: &[(f64, f64)]) -> f64 {
    let (xs, ys): (Vec<f64>, Vec<f64>) = xy.iter().copied().unzip();
    let (a, b): (Summary, Summary) = (xs.iter().collect(), ys.iter().collect());
    xy.iter().map(|(x, y)| (x - a.mean) * (y - b.mean)).sum::<f64>() / (a.m2 * b.m2).sqrt()
}

fn main() {
    let rolls: Vec<u32> = Lcg(42).map(|x| x % 6 + 1).take(600).collect();
    let xs: Vec<f64> = rolls.iter().map(|&r| r.into()).collect();
    let s: Summary = xs.iter().collect();
    println!("{s} | {s:.1}");
    let (a, b) = xs.split_at(137);
    let m = a.iter().collect::<Summary>().merge(b.iter().collect());
    println!("{} {}", (m.mean - s.mean).abs() < 1e-9, (m.variance().unwrap() - s.variance().unwrap()).abs() < 1e-9);
    println!("{:?} {:?}", rolls.iter().median(), iter::empty::<i32>().median());
    println!("{:?}", rolls.iter().counts().into_iter().collect::<BTreeMap<_, _>>());
    println!("{:?} {:?}", mode(&rolls), mode(&["b", "a", "b", "a", "c"]));
    for (from, n) in histogram(&xs, 5) { println!("{from:5.2} {:<50}|{n}", "=".repeat(n / 6)); }
    println!("{:?}", "mississippi".chars().distinct().collect::<String>());
    let ups = rolls.iter().pairs().filter(|(a, b)| a < b).count();
    println!("{ups} {:?} {:?}", (1..5).pairs().size_hint(), [1, 4, 9, 16].iter().pairs().map(|(a, b)| b - a).collect::<Vec<i32>>());
    let longest = rolls.chunk_by(|a, b| a == b).max_by_key(|r| r.len()).map(|r| (r[0], r.len()));
    println!("{longest:?}");
    let moving: Vec<f64> = xs[..12].windows(4).map(|w| w.iter().sum::<f64>() / 4.0).collect();
    println!("{moving:?}");
    let running: Vec<u32> = rolls.iter().take(10).scan(0, |t, &x| { *t += x; Some(*t) }).take_while(|t| *t < 30).collect();
    println!("{running:?}");
    let line: Vec<(f64, f64)> = (0..20).map(|i| (i as f64, 3.0 * i as f64 - 7.0 + if i % 2 == 0 { 0.5 } else { -0.5 })).collect();
    println!("{:.6}", correlation(&line));
    let mut sorted = xs.clone(); sorted.sort_by(f64::total_cmp);
    let q = |p: f64| sorted[((sorted.len() - 1) as f64 * p).round() as usize];
    println!("{:?} {}", [0.1, 0.25, 0.5, 0.75, 0.9].map(q), sorted.partition_point(|&x| x < 3.0));
    let (even, odd): (Vec<u32>, Vec<u32>) = rolls.iter().partition(|&&x| x % 2 == 0);
    println!("{} {} {}", even.len(), odd.len(), even.iter().take(9).product::<u32>().checked_ilog2().is_some());
    let mut z = Summary::default(); z.extend([1.0, 2.0, 4.0].into_iter().chain(iter::once(8.0)).rev()); println!("{z:?}");
    println!("{:?}", iter::successors(Some(27u64), |&n| (n != 1).then(|| if n % 2 == 0 { n / 2 } else { 3 * n + 1 })).enumerate().max_by_key(|p| p.1));
    println!("{:?}", ["3", "x", "5"].iter().map(|s| s.parse::<i32>()).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string()));
    println!("{:?}", (1..=4).flat_map(|i| (i..=4).map(move |j| (i, j))).filter(|(i, j)| (i + j) % 3 == 0).last());
}
