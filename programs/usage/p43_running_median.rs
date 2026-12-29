use std::cmp::Reverse;
use std::collections::BinaryHeap;

struct RunningMedian {
    low: BinaryHeap<i64>,
    high: BinaryHeap<Reverse<i64>>,
    count: usize,
    sum: i64,
}

impl RunningMedian {
    fn new() -> Self {
        Self {
            low: BinaryHeap::new(),
            high: BinaryHeap::new(),
            count: 0,
            sum: 0,
        }
    }

    fn push(&mut self, val: i64) {
        self.count += 1;
        self.sum += val;

        if self.low.peek().is_none_or(|&top| val <= top) {
            self.low.push(val);
        } else {
            self.high.push(Reverse(val));
        }

        if self.low.len() > self.high.len() + 1 {
            let moved = self.low.pop().unwrap();
            self.high.push(Reverse(moved));
        } else if self.high.len() > self.low.len() {
            let Reverse(moved) = self.high.pop().unwrap();
            self.low.push(moved);
        }
    }

    fn median(&self) -> f64 {
        if self.low.len() > self.high.len() {
            *self.low.peek().unwrap() as f64
        } else {
            let a = *self.low.peek().unwrap() as f64;
            let b = self.high.peek().unwrap().0 as f64;
            (a + b) * 0.5
        }
    }

    fn mean(&self) -> f64 {
        self.sum as f64 / self.count as f64
    }
}

struct Lcg(u64);

impl Lcg {
    fn next_i64(&mut self) -> i64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % 1000) as i64 - 500
    }
}

fn main() {
    let mut rm = RunningMedian::new();
    let mut rng = Lcg(12345);
    let mut all = Vec::new();

    for step in 1..=200 {
        let v = rng.next_i64();
        rm.push(v);
        all.push(v);
        if step % 50 == 0 {
            let mut check = all.clone();
            check.sort();
            let mid = check.len() / 2;
            let exact = if check.len() % 2 == 1 {
                check[mid] as f64
            } else {
                (check[mid - 1] + check[mid]) as f64 * 0.5
            };
            assert!((rm.median() - exact).abs() < 1e-9);
            println!("step={step:3} median={:7.2} mean={:7.2}", rm.median(), rm.mean());
        }
    }
}
