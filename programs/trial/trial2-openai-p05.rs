use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

struct Generator(u32);

impl Generator {
    fn draw(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.0 as u64 * limit as u64) >> 32) as u32
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Event {
    Finish(usize),
    Arrival,
}

#[derive(Default)]
struct Counter {
    occupied: bool,
    served: u32,
    busy_minutes: u32,
}

fn main() {
    const CUSTOMERS: u32 = 200;
    let mut rng = Generator(42);
    let mut events = BinaryHeap::new();
    let mut time = 0;
    for _ in 0..CUSTOMERS {
        time += rng.draw(5);
        events.push(Reverse((time, Event::Arrival)));
    }

    let mut counters: [Counter; 3] = Default::default();
    let mut queue = VecDeque::new();
    let mut longest = 0;
    let mut waits = Vec::new();
    let mut queue_minutes = 0;
    let mut last = 0;
    while let Some(Reverse((now, event))) = events.pop() {
        queue_minutes += queue.len() as u32 * (now - last);
        last = now;
        match event {
            Event::Finish(index) => counters[index].occupied = false,
            Event::Arrival => queue.push_back(now),
        }

        for (index, counter) in counters.iter_mut().enumerate() {
            if counter.occupied {
                continue;
            }
            let Some(arrival) = queue.pop_front() else {
                break;
            };
            waits.push(now - arrival);
            let duration = 2 + rng.draw(9);
            counter.occupied = true;
            counter.served += 1;
            counter.busy_minutes += duration;
            events.push(Reverse((now + duration, Event::Finish(index))));
        }
        longest = longest.max(queue.len());
    }

    waits.sort_unstable();
    assert_eq!(waits.len(), CUSTOMERS as usize);
    assert_eq!(queue_minutes, waits.iter().sum::<u32>());
    println!("{CUSTOMERS} customers in {last} minutes");
    println!("Longest queue: {longest}");
    println!("Mean queue: {:.2}", queue_minutes as f64 / last as f64);
    println!(
        "Mean wait: {:.2} minutes",
        queue_minutes as f64 / CUSTOMERS as f64
    );
    println!(
        "95th percentile wait: {} minutes",
        waits[waits.len() * 95 / 100 - 1]
    );
    for (i, counter) in counters.iter().enumerate() {
        let utilization = 100.0 * counter.busy_minutes as f64 / last as f64;
        println!(
            "Counter {}: {} served, {utilization:.1}% busy",
            i + 1,
            counter.served
        );
    }
}
