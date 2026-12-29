use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn range(&mut self, lo: u64, hi: u64) -> u64 {
        lo + (self.next_u64() % (hi - lo + 1))
    }
}

#[derive(Eq, PartialEq, Ord, PartialOrd)]
enum EventKind {
    Departure { counter: usize, customer_id: usize },
    Arrival { customer_id: usize },
}

#[derive(Eq, PartialEq, Ord, PartialOrd)]
struct Event {
    time: u64,
    seq: usize,
    kind: EventKind,
}

struct Customer {
    id: usize,
    arrival: u64,
    service: u64,
}

fn main() {
    const COUNTERS: usize = 3;
    const TOTAL_CUSTOMERS: usize = 80;

    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut heap: BinaryHeap<Reverse<Event>> = BinaryHeap::new();
    let mut queue: VecDeque<Customer> = VecDeque::new();
    let mut busy = [false; COUNTERS];
    let mut served_by = [0usize; COUNTERS];
    let mut busy_time = [0u64; COUNTERS];

    let mut customers = Vec::with_capacity(TOTAL_CUSTOMERS);
    let mut t = 0u64;
    let mut seq = 0usize;
    for id in 0..TOTAL_CUSTOMERS {
        t += rng.range(1, 5);
        let service = rng.range(4, 14);
        customers.push((t, service));
        heap.push(Reverse(Event { time: t, seq, kind: EventKind::Arrival { customer_id: id } }));
        seq += 1;
    }

    let mut total_wait = 0u64;
    let mut max_wait = 0u64;
    let mut waited_count = 0usize;
    let mut total_service = 0u64;
    let mut max_queue = 0usize;
    let mut end_time = 0u64;

    while let Some(Reverse(ev)) = heap.pop() {
        end_time = ev.time;
        match ev.kind {
            EventKind::Arrival { customer_id } => {
                let (arrival, service) = customers[customer_id];
                if let Some(c) = busy.iter().position(|&b| !b) {
                    busy[c] = true;
                    served_by[c] += 1;
                    busy_time[c] += service;
                    total_service += service;
                    heap.push(Reverse(Event {
                        time: ev.time + service,
                        seq,
                        kind: EventKind::Departure { counter: c, customer_id },
                    }));
                    seq += 1;
                } else {
                    queue.push_back(Customer { id: customer_id, arrival, service });
                    max_queue = max_queue.max(queue.len());
                }
            }
            EventKind::Departure { counter, .. } => {
                if let Some(next) = queue.pop_front() {
                    let wait = ev.time - next.arrival;
                    total_wait += wait;
                    max_wait = max_wait.max(wait);
                    if wait > 0 { waited_count += 1; }
                    served_by[counter] += 1;
                    busy_time[counter] += next.service;
                    total_service += next.service;
                    heap.push(Reverse(Event {
                        time: ev.time + next.service,
                        seq,
                        kind: EventKind::Departure { counter, customer_id: next.id },
                    }));
                    seq += 1;
                } else {
                    busy[counter] = false;
                }
            }
        }
    }

    println!("=== 3-Counter Queue Simulation ({TOTAL_CUSTOMERS} customers) ===");
    println!("Simulation span     : {end_time} min");
    println!("Waited in queue     : {waited_count} / {TOTAL_CUSTOMERS} ({:.1}%)", waited_count as f64 * 100.0 / TOTAL_CUSTOMERS as f64);
    println!("Average wait time   : {:.2} min (max {max_wait} min)", total_wait as f64 / TOTAL_CUSTOMERS as f64);
    println!("Average service time: {:.2} min", total_service as f64 / TOTAL_CUSTOMERS as f64);
    println!("Peak queue length   : {max_queue} customers");
    println!("Throughput          : {:.2} customers/hour", TOTAL_CUSTOMERS as f64 * 60.0 / end_time as f64);
    println!("--- Per-Counter Utilization ---");
    for c in 0..COUNTERS {
        let util = busy_time[c] as f64 * 100.0 / end_time as f64;
        println!("  Counter {}: served {:>2} | busy {:>3} min | util {:>5.1}%", c + 1, served_by[c], busy_time[c], util);
    }
    let avg_util = busy_time.iter().sum::<u64>() as f64 * 100.0 / (COUNTERS as u64 * end_time) as f64;
    println!("Overall utilization : {avg_util:.1}%");
}
