use std::cell::RefCell;
use std::rc::Rc;
#[derive(Default, Debug)]
struct Stats {
    count: usize,
    total: i64,
    lowest: Option<i64>,
    highest: Option<i64>,
}
impl Stats {
    fn add(&mut self, x: i64) {
        self.count += 1;
        self.total += x;
        self.lowest = Some(self.lowest.map_or(x, |v| v.min(x)));
        self.highest = Some(self.highest.map_or(x, |v| v.max(x)));
    }
    fn report(&self) {
        println!("{} values, total {}", self.count, self.total);
        if let (Some(lo), Some(hi)) = (self.lowest, self.highest) {
            println!("min {lo} max {hi} range {}", hi - lo);
        }
    }
}
struct Samples {
    remaining: usize,
    state: i64,
    stats: Rc<RefCell<Stats>>,
}
impl Samples {
    fn new(count: usize, seed: i64, stats: Rc<RefCell<Stats>>) -> Self {
        Self {
            remaining: count,
            state: seed,
            stats,
        }
    }
}
impl Iterator for Samples {
    type Item = i64;
    fn next(&mut self) -> Option<i64> {
        if self.remaining == 0 {
            return None;
        }
        self.remaining -= 1;
        self.state = self.state * 16807 % 2147483647;
        let x = self.state % 101 - 50;
        self.stats.borrow_mut().add(x);
        Some(x)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}
fn analyze(values: &[i64]) -> Vec<i64> {
    let mut result = Vec::new();
    let Some((&first, rest)) = values.split_first() else {
        return result;
    };
    let mut sign = first.signum();
    let mut length = 1;
    for &v in rest {
        if v.signum() == sign {
            length += 1;
        } else {
            result.push(sign);
            result.push(length);
            sign = v.signum();
            length = 1;
        }
    }
    result.push(sign);
    result.push(length);
    result
}
fn main() {
    let stats = Rc::new(RefCell::new(Stats::default()));
    let mut output = Stats::default();
    for seed in [3, 5, 7, 23] {
        let stream = Samples::new(3000, seed, Rc::clone(&stats));
        let values: Vec<_> = stream.collect();
        let result = analyze(&values);
        println!("seed {seed}, {} results", result.len());
        for x in result.iter().take(5) {
            print!("{x} ");
        }
        println!();
        for x in result {
            output.add(x);
        }
    }
    println!("input");
    stats.borrow().report();
    println!("output");
    output.report();
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty() {
        assert!(analyze(&[]).is_empty());
    }
    #[test]
    fn exhaustion() {
        let stats = Rc::new(RefCell::new(Stats::default()));
        let mut s = Samples::new(1, 1, stats.clone());
        assert_eq!(s.size_hint(), (1, Some(1)));
        assert!(s.next().is_some());
        assert_eq!(s.next(), None);
        assert_eq!(s.next(), None);
        assert_eq!(stats.borrow().count, 1);
    }
    #[test]
    fn shared() {
        let stats = Rc::new(RefCell::new(Stats::default()));
        let a = Samples::new(2, 1, stats.clone());
        let b = Samples::new(3, 2, stats.clone());
        let values: Vec<_> = a.chain(b).collect();
        assert_eq!(stats.borrow().count, 5);
        assert_eq!(stats.borrow().total, values.iter().sum::<i64>());
    }
    #[test]
    fn extrema() {
        let mut s = Stats::default();
        for x in [4, -1, 7, 2] {
            s.add(x);
        }
        assert_eq!(s.lowest, Some(-1));
        assert_eq!(s.highest, Some(7));
    }

    #[test]
    fn blank_stats() {
        let stats = Stats::default();
        assert_eq!(stats.lowest, None);
        assert_eq!(stats.highest, None);
        assert_eq!(stats.total, 0);
    }

    #[test]
    fn lazy_consumption() {
        let stats = Rc::new(RefCell::new(Stats::default()));
        let mut stream = Samples::new(20, 2, stats.clone());
        assert_eq!(stats.borrow().count, 0);
        let prefix: Vec<_> = stream.by_ref().take(7).collect();
        assert_eq!(prefix.len(), 7);
        assert_eq!(stats.borrow().count, 7);
        assert_eq!(stream.size_hint().0, 13);
        assert_eq!(stream.count(), 13);
        assert_eq!(stats.borrow().count, 20);
    }

    #[test]
    fn constant_source() {
        let stats = Rc::new(RefCell::new(Stats::default()));
        let stream = Samples::new(8, 0, stats.clone());
        let values: Vec<_> = stream.collect();
        assert_eq!(values, vec![-50; 8]);
        assert_eq!(stats.borrow().total, -400);
        assert_eq!(stats.borrow().lowest, Some(-50));
        assert_eq!(stats.borrow().highest, Some(-50));
    }
}
