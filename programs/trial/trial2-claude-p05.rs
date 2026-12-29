//! Event simulation of a shop: one queue, three counters, reproducible arrivals.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

/// A xorshift64* generator; good enough for a simulation and always the same.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A number in `low..=high`.
    fn between(&mut self, low: u64, high: u64) -> u64 {
        low + (self.next() >> 16) % (high - low + 1)
    }
}

// The order of the variants matters: at equal times a counter becomes free before anyone arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Event {
    Finished { counter: usize },
    Arrival { customer: usize },
}

#[derive(Debug, Default, Clone)]
struct Counter {
    busy: bool,
    served: u32,
    busy_seconds: u64,
}

struct Shop {
    now: u64,
    rng: Rng,
    events: BinaryHeap<Reverse<(u64, Event)>>,
    queue: VecDeque<(usize, u64)>,
    counters: Vec<Counter>,
    waits: Vec<u64>,
    longest_queue: usize,
    gave_up: Vec<usize>,
}

impl Shop {
    const MAX_QUEUE: usize = 8;

    fn new(seed: u64, counters: usize) -> Self {
        Shop {
            now: 0,
            rng: Rng(seed),
            events: BinaryHeap::new(),
            queue: VecDeque::new(),
            counters: vec![Counter::default(); counters],
            waits: Vec::new(),
            longest_queue: 0,
            gave_up: Vec::new(),
        }
    }

    fn run(&mut self, customers: usize) {
        let mut time = 0;
        for customer in 1..=customers {
            time += self.rng.between(5, 75);
            self.events.push(Reverse((time, Event::Arrival { customer })));
        }
        while let Some(Reverse((time, event))) = self.events.pop() {
            self.now = time;
            match event {
                Event::Arrival { customer } if self.queue.len() >= Self::MAX_QUEUE => self.gave_up.push(customer),
                Event::Arrival { customer } => self.queue.push_back((customer, time)),
                Event::Finished { counter } => self.counters[counter].busy = false,
            }
            self.serve_waiting();
            self.longest_queue = self.longest_queue.max(self.queue.len());
        }
    }

    fn serve_waiting(&mut self) {
        while let Some(index) = self.counters.iter().position(|counter| !counter.busy) {
            let Some((_, arrived)) = self.queue.pop_front() else { return };
            // Later counters are staffed by slower beginners.
            let duration = self.rng.between(60, 150) + 15 * index as u64;
            let counter = &mut self.counters[index];
            counter.busy = true;
            counter.served += 1;
            counter.busy_seconds += duration;
            self.waits.push(self.now - arrived);
            self.events.push(Reverse((self.now + duration, Event::Finished { counter: index })));
        }
    }
}

fn clock(seconds: u64) -> String {
    format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

fn main() {
    const CUSTOMERS: usize = 200;

    let mut shop = Shop::new(2024, 3);
    shop.run(CUSTOMERS);

    println!("Closed after {}", clock(shop.now));
    println!("Customers: {CUSTOMERS}, served {}, gave up {}", shop.waits.len(), shop.gave_up.len());
    println!("Longest queue: {}", shop.longest_queue);
    for (number, counter) in shop.counters.iter().enumerate() {
        println!(
            "Counter {}: {:>3} customers, busy {:>5.1} %, {:.1} s each",
            number + 1,
            counter.served,
            100.0 * counter.busy_seconds as f64 / shop.now as f64,
            counter.busy_seconds as f64 / f64::from(counter.served),
        );
    }

    let mut waits = shop.waits;
    waits.sort_unstable();
    let mean = waits.iter().sum::<u64>() as f64 / waits.len() as f64;
    let percentile = |p: usize| waits[(waits.len() - 1) * p / 100];
    println!("Wait: mean {mean:.1} s, median {} s, 90 % under {} s, worst {} s", percentile(50), percentile(90), percentile(100));

    println!("Waiting times:");
    for start in (0..=percentile(100)).step_by(60) {
        let count = waits.iter().filter(|&&wait| (start..start + 60).contains(&wait)).count();
        println!("{:>4}-{:<4}{count:>4} {}", start, start + 59, "#".repeat(count.div_ceil(2)));
    }
}
