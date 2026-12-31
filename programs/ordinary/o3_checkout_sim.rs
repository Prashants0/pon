//! Discrete event simulation of a shop with several checkouts, driven by a priority queue of events.
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum EventKind {
    Departure { till: usize },
    Arrival,
    Report,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Event {
    time: u64,
    sequence: u64,
    kind: EventKind,
}

#[derive(Debug, Clone, Copy)]
struct Customer {
    id: u32,
    arrived: u64,
    items: u32,
}

#[derive(Debug, Default)]
struct Till {
    queue: VecDeque<Customer>,
    serving: Option<Customer>,
    busy_time: u64,
    served: u32,
    express: bool,
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    /// Exponentially distributed waiting time with the given mean, at least 1.
    fn exponential(&mut self, mean: f64) -> u64 {
        let u = (self.next() >> 11) as f64 / (1u64 << 53) as f64;
        (-mean * (1.0 - u).ln()).ceil().max(1.0) as u64
    }
}

#[derive(Default)]
struct Stats {
    waits: Vec<u64>,
    longest_queue: usize,
    turned_away: u32,
}

struct Shop {
    now: u64,
    events: BinaryHeap<Reverse<Event>>,
    sequence: u64,
    tills: Vec<Till>,
    rng: Rng,
    stats: Stats,
    next_customer: u32,
    closing: u64,
    log: Vec<String>,
}

impl Shop {
    fn new(tills: usize, express: usize, seed: u64, closing: u64) -> Self {
        let tills = (0..tills).map(|i| Till { express: i < express, ..Default::default() }).collect();
        let mut shop = Shop {
            now: 0,
            events: BinaryHeap::new(),
            sequence: 0,
            tills,
            rng: Rng(seed),
            stats: Stats::default(),
            next_customer: 1,
            closing,
            log: vec![],
        };
        shop.schedule(0, EventKind::Arrival);
        for t in (600..=closing).step_by(600) {
            shop.schedule(t, EventKind::Report);
        }
        shop
    }

    fn schedule(&mut self, delay: u64, kind: EventKind) {
        self.sequence += 1;
        self.events.push(Reverse(Event { time: self.now + delay, sequence: self.sequence, kind }));
    }

    fn service_time(&mut self, customer: &Customer) -> u64 {
        20 + customer.items as u64 * 4 + self.rng.below(15)
    }

    fn start_service(&mut self, till: usize) {
        let Some(customer) = self.tills[till].queue.pop_front() else { return };
        self.stats.waits.push(self.now - customer.arrived);
        let duration = self.service_time(&customer);
        let t = &mut self.tills[till];
        t.serving = Some(customer);
        t.busy_time += duration;
        self.schedule(duration, EventKind::Departure { till });
    }

    fn choose_till(&self, customer: &Customer) -> Option<usize> {
        self.tills
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.express || customer.items <= 5)
            .map(|(i, t)| (t.queue.len() + usize::from(t.serving.is_some()), i))
            .min()
            .filter(|&(length, _)| length < 6)
            .map(|(_, i)| i)
    }

    fn handle(&mut self, event: Event) {
        self.now = event.time;
        match event.kind {
            EventKind::Arrival => {
                let customer = Customer { id: self.next_customer, arrived: self.now, items: 1 + self.rng.below(24) as u32 };
                self.next_customer += 1;
                match self.choose_till(&customer) {
                    Some(till) => {
                        self.tills[till].queue.push_back(customer);
                        self.stats.longest_queue = self.stats.longest_queue.max(self.tills[till].queue.len());
                        if self.tills[till].serving.is_none() {
                            self.start_service(till);
                        }
                    }
                    None => {
                        self.stats.turned_away += 1;
                        if self.stats.turned_away <= 3 {
                            self.log.push(format!("t={:>4}: customer {} with {} items leaves, all queues are full", self.now, customer.id, customer.items));
                        }
                    }
                }
                let rush = (1200..2400).contains(&self.now);
                let gap = self.rng.exponential(if rush { 14.0 } else { 40.0 });
                if self.now + gap < self.closing {
                    self.schedule(gap, EventKind::Arrival);
                }
            }
            EventKind::Departure { till } => {
                let done = self.tills[till].serving.take().expect("a departure needs a customer");
                self.tills[till].served += 1;
                if done.id % 40 == 0 {
                    self.log.push(format!("t={:>4}: customer {} done at till {till} after {}s in the shop", self.now, done.id, self.now - done.arrived));
                }
                self.start_service(till);
            }
            EventKind::Report => {
                let queues: Vec<String> = self.tills.iter().map(|t| format!("{}{}", t.queue.len(), if t.serving.is_some() { "*" } else { "" })).collect();
                self.log.push(format!("t={:>4}: queues [{}], {} events waiting", self.now, queues.join(" "), self.events.len()));
            }
        }
    }

    fn run(&mut self) {
        while let Some(Reverse(event)) = self.events.pop() {
            debug_assert!(event.time >= self.now, "time runs backwards");
            self.handle(event);
        }
    }
}

fn percentile(sorted: &[u64], p: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let rank = (p / 100.0 * (sorted.len() - 1) as f64).round() as usize;
    sorted[rank]
}

fn summary(tills: usize, express: usize, seed: u64, verbose: bool) {
    let mut shop = Shop::new(tills, express, seed, 3600);
    shop.run();
    if verbose {
        for line in &shop.log {
            println!("  {line}");
        }
    }
    let mut waits = std::mem::take(&mut shop.stats.waits);
    waits.sort_unstable();
    let mean = waits.iter().sum::<u64>() as f64 / waits.len().max(1) as f64;
    println!(
        "{tills} tills ({express} express), seed {seed}: {} served, {} turned away, wait mean {mean:.1}s median {}s p95 {}s max {}s, longest queue {}",
        waits.len(),
        shop.stats.turned_away,
        percentile(&waits, 50.0),
        percentile(&waits, 95.0),
        waits.last().copied().unwrap_or_default(),
        shop.stats.longest_queue,
    );
    for (i, till) in shop.tills.iter().enumerate() {
        let load = till.busy_time as f64 / shop.now as f64 * 100.0;
        let bar = "=".repeat((load / 5.0) as usize);
        println!("    till {i}{} served {:>3} busy {load:>5.1}% {bar}", if till.express { "x" } else { " " }, till.served);
    }
    assert_eq!(shop.tills.iter().map(|t| t.served as usize).sum::<usize>(), waits.len());
    println!("    closed at t={}", shop.now);
}

fn main() {
    summary(3, 1, 7, true);
    for tills in 1..=5 {
        summary(tills, usize::from(tills > 2), 2024, false);
    }
    let mut order = BinaryHeap::new();
    for (time, sequence, kind) in [(5, 2, EventKind::Arrival), (5, 1, EventKind::Report), (3, 9, EventKind::Departure { till: 1 }), (5, 1, EventKind::Arrival)] {
        order.push(Reverse(Event { time, sequence, kind }));
    }
    let sorted: Vec<_> = std::iter::from_fn(|| order.pop()).map(|Reverse(e)| format!("{}/{}/{:?}", e.time, e.sequence, e.kind)).collect();
    println!("{sorted:#?}");
}
