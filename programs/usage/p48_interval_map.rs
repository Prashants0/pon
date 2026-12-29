#[derive(Debug, Clone, PartialEq, Eq)]
struct IntervalSet {
    // Disjoint, non-adjacent half-open intervals [start, end)
    ranges: Vec<(i64, i64)>,
}

impl IntervalSet {
    fn new() -> Self {
        Self { ranges: Vec::new() }
    }

    fn add(&mut self, mut start: i64, mut end: i64) {
        if start >= end {
            return;
        }
        let mut next = Vec::with_capacity(self.ranges.len() + 1);
        let mut placed = false;
        for &(a, b) in &self.ranges {
            if b < start {
                next.push((a, b));
            } else if end < a {
                if !placed {
                    next.push((start, end));
                    placed = true;
                }
                next.push((a, b));
            } else {
                start = start.min(a);
                end = end.max(b);
            }
        }
        if !placed {
            next.push((start, end));
        }
        self.ranges = next;
    }

    fn remove(&mut self, start: i64, end: i64) {
        if start >= end {
            return;
        }
        let mut next = Vec::with_capacity(self.ranges.len() + 1);
        for &(a, b) in &self.ranges {
            if b <= start || a >= end {
                next.push((a, b));
            } else {
                if a < start {
                    next.push((a, start));
                }
                if end < b {
                    next.push((end, b));
                }
            }
        }
        self.ranges = next;
    }

    fn contains(&self, x: i64) -> bool {
        let idx = self.ranges.partition_point(|&(_, b)| b <= x);
        idx < self.ranges.len() && self.ranges[idx].0 <= x && x < self.ranges[idx].1
    }

    fn total_len(&self) -> i64 {
        self.ranges.iter().map(|&(a, b)| b - a).sum()
    }

    fn intersect(&self, other: &Self) -> Self {
        let mut out = Vec::new();
        let (mut i, mut j) = (0, 0);
        while i < self.ranges.len() && j < other.ranges.len() {
            let (a1, b1) = self.ranges[i];
            let (a2, b2) = other.ranges[j];
            let lo = a1.max(a2);
            let hi = b1.min(b2);
            if lo < hi {
                out.push((lo, hi));
            }
            if b1 < b2 { i += 1; } else { j += 1; }
        }
        Self { ranges: out }
    }
}

fn main() {
    let mut a = IntervalSet::new();
    for (s, e) in [(10, 20), (1, 5), (4, 12), (25, 30), (20, 22)] {
        a.add(s, e);
    }
    println!("A = {:?} len={}", a.ranges, a.total_len());
    a.remove(6, 15);
    println!("A after remove [6,15) = {:?} len={}", a.ranges, a.total_len());

    let mut b = IntervalSet::new();
    b.add(3, 18);
    b.add(21, 28);
    let inter = a.intersect(&b);
    println!("A & B = {:?} len={}", inter.ranges, inter.total_len());
    for q in [0, 5, 6, 15, 22, 27, 30] {
        println!("  contains({q}) = {}", a.contains(q));
    }
}
