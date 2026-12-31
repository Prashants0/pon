//! A bounded queue built from a mutex and two condition variables, and a pipeline
//! of producer, transformer and consumer threads that passes work through it.
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

struct Inner<T> {
    items: VecDeque<T>,
    closed: bool,
    high_water: usize,
}

pub struct BoundedQueue<T> {
    inner: Mutex<Inner<T>>,
    not_full: Condvar,
    not_empty: Condvar,
    capacity: usize,
    blocked_pushes: AtomicUsize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Closed<T>(pub T);

impl<T> BoundedQueue<T> {
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "a queue needs room for at least one item");
        BoundedQueue {
            inner: Mutex::new(Inner { items: VecDeque::with_capacity(capacity), closed: false, high_water: 0 }),
            not_full: Condvar::new(),
            not_empty: Condvar::new(),
            capacity,
            blocked_pushes: AtomicUsize::new(0),
        }
    }

    /// Waits while the queue is full. Gives the item back if the queue is closed.
    pub fn push(&self, item: T) -> Result<(), Closed<T>> {
        let mut inner = self.inner.lock().unwrap();
        if inner.items.len() == self.capacity && !inner.closed {
            self.blocked_pushes.fetch_add(1, Ordering::Relaxed);
        }
        while inner.items.len() == self.capacity && !inner.closed {
            inner = self.not_full.wait(inner).unwrap();
        }
        if inner.closed {
            return Err(Closed(item));
        }
        inner.items.push_back(item);
        inner.high_water = inner.high_water.max(inner.items.len());
        drop(inner);
        self.not_empty.notify_one();
        Ok(())
    }

    /// Waits for an item; `None` once the queue is closed and empty.
    pub fn pop(&self) -> Option<T> {
        let mut inner = self.not_empty.wait_while(self.inner.lock().unwrap(), |inner| inner.items.is_empty() && !inner.closed).unwrap();
        let item = inner.items.pop_front();
        drop(inner);
        if item.is_some() {
            self.not_full.notify_one();
        }
        item
    }

    pub fn try_pop(&self) -> Option<T> {
        let item = self.inner.lock().unwrap().items.pop_front();
        if item.is_some() {
            self.not_full.notify_one();
        }
        item
    }

    pub fn pop_timeout(&self, timeout: Duration) -> Option<T> {
        let guard = self.inner.lock().unwrap();
        let (mut inner, _result) = self.not_empty.wait_timeout_while(guard, timeout, |inner| inner.items.is_empty() && !inner.closed).unwrap();
        inner.items.pop_front()
    }

    pub fn close(&self) {
        self.inner.lock().unwrap().closed = true;
        self.not_empty.notify_all();
        self.not_full.notify_all();
    }

    pub fn high_water(&self) -> usize {
        self.inner.lock().unwrap().high_water
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Reading {
    sensor: u32,
    sequence: u32,
    value: f64,
}

#[derive(Debug, Default, Clone, PartialEq)]
struct Summary {
    count: u64,
    sum: f64,
    min: f64,
    max: f64,
    out_of_order: u32,
    last_sequence: Option<u32>,
}

fn collatz_steps(mut n: u64) -> u32 {
    let mut steps = 0;
    while n != 1 {
        n = if n % 2 == 0 { n / 2 } else { 3 * n + 1 };
        steps += 1;
    }
    steps
}

fn run_pipeline(sensors: u32, per_sensor: u32, transformers: usize, capacity: usize) {
    let raw: Arc<BoundedQueue<Reading>> = Arc::new(BoundedQueue::new(capacity));
    let cooked = Arc::new(BoundedQueue::new(capacity));
    let work_done = Arc::new(AtomicU64::new(0));

    let producers: Vec<_> = (0..sensors)
        .map(|sensor| {
            let raw = Arc::clone(&raw);
            thread::spawn(move || {
                for sequence in 0..per_sensor {
                    let value = f64::from((sensor * 31 + sequence * 17) % 100) / 4.0;
                    raw.push(Reading { sensor, sequence, value }).expect("the raw queue stays open while producers run");
                }
                per_sensor
            })
        })
        .collect();

    let workers: Vec<_> = (0..transformers)
        .map(|_| {
            let (raw, cooked, work_done) = (raw.clone(), cooked.clone(), work_done.clone());
            thread::spawn(move || {
                let mut handled = 0u32;
                while let Some(mut reading) = raw.pop() {
                    // Some real work per item, and a change of the value: Celsius to Fahrenheit.
                    work_done.fetch_add(u64::from(collatz_steps(u64::from(reading.sequence) + 27)), Ordering::Relaxed);
                    reading.value = reading.value * 9.0 / 5.0 + 32.0;
                    if cooked.push(reading).is_err() {
                        break;
                    }
                    handled += 1;
                }
                handled
            })
        })
        .collect();

    let consumer = {
        let cooked = Arc::clone(&cooked);
        thread::spawn(move || {
            let mut summaries = vec![Summary { min: f64::INFINITY, max: f64::NEG_INFINITY, ..Summary::default() }; sensors as usize];
            while let Some(reading) = cooked.pop() {
                let s = &mut summaries[reading.sensor as usize];
                s.count += 1;
                s.sum += reading.value;
                s.min = s.min.min(reading.value);
                s.max = s.max.max(reading.value);
                if s.last_sequence.is_some_and(|last| reading.sequence < last) {
                    s.out_of_order += 1;
                }
                s.last_sequence = Some(reading.sequence);
            }
            summaries
        })
    };

    let produced: u32 = producers.into_iter().map(|p| p.join().unwrap()).sum();
    raw.close();
    let handled: Vec<u32> = workers.into_iter().map(|w| w.join().unwrap()).collect();
    cooked.close();
    let summaries = consumer.join().unwrap();

    println!("{sensors} sensors x {per_sensor}, {transformers} transformers, capacity {capacity}:");
    println!("  produced {produced}, transformed {}, consumed {}", handled.iter().sum::<u32>(), summaries.iter().map(|s| s.count).sum::<u64>());
    println!("  every transformer got work: {}; collatz steps in total: {}", handled.iter().all(|&h| h > 0) || transformers as u32 > produced, work_done.load(Ordering::Relaxed));
    for (sensor, s) in summaries.iter().enumerate().take(3) {
        println!("  sensor {sensor}: n={} mean={:.3} min={} max={}", s.count, s.sum / s.count as f64, s.min, s.max);
    }
    if transformers == 1 {
        println!("  with one transformer nothing overtakes: {}", summaries.iter().all(|s| s.out_of_order == 0));
    }
    println!("  queue never held more than its capacity: {}", raw.high_water() <= capacity && cooked.high_water() <= capacity);
}

fn main() {
    let queue = BoundedQueue::new(2);
    assert_eq!(queue.push('a'), Ok(()));
    assert_eq!(queue.push('b'), Ok(()));
    println!("try_pop {:?}, then {:?}, then {:?}", queue.try_pop(), queue.try_pop(), queue.try_pop());
    println!("pop with timeout on an empty queue: {:?}", queue.pop_timeout(Duration::from_millis(20)));
    queue.push('c').unwrap();
    queue.close();
    println!("push after close: {:?}; pop: {:?}, {:?}", queue.push('d'), queue.pop(), queue.pop());

    // A pusher blocked on a full queue is woken when the queue is closed and gets its item back.
    let full = Arc::new(BoundedQueue::new(1));
    full.push(1).unwrap();
    let pusher = {
        let full = Arc::clone(&full);
        thread::spawn(move || full.push(2))
    };
    while full.blocked_pushes.load(Ordering::Relaxed) == 0 {
        thread::yield_now();
    }
    full.close();
    println!("blocked pusher: {:?}", pusher.join().unwrap());

    run_pipeline(4, 500, 1, 8);
    run_pipeline(6, 400, 4, 3);
    run_pipeline(1, 2000, 3, 64);
    run_pipeline(3, 0, 2, 1);

    // Scoped threads may borrow from the stack: sum a big table in parts.
    let table: Vec<u64> = (1..=200_000).collect();
    let chunk = table.len().div_ceil(4);
    let total = AtomicU64::new(0);
    let partials: Vec<u64> = thread::scope(|scope| {
        let handles: Vec<_> = table
            .chunks(chunk)
            .map(|part| {
                let total = &total;
                scope.spawn(move || {
                    let sum: u64 = part.iter().sum();
                    total.fetch_add(sum, Ordering::SeqCst);
                    sum
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    println!("partial sums {partials:?} give {}", total.into_inner());
    let result = thread::spawn(|| BoundedQueue::<u8>::new(0)).join();
    println!("a queue without room: {}", if result.is_err() { "the thread panicked" } else { "created" });
}
