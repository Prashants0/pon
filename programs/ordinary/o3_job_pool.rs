//! A thread pool with a job channel, results coming back over channels, panics that are
//! caught per job, and a parallel word count on top of it.
use std::collections::{BTreeMap, HashMap};
use std::panic::{self, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

type Job = Box<dyn FnOnce() + Send + 'static>;

enum Message {
    Run(Job),
    Stop,
}

pub struct Pool {
    workers: Vec<JoinHandle<usize>>,
    sender: Sender<Message>,
}

#[derive(Debug, PartialEq)]
pub enum JobError {
    Panicked(String),
    PoolGone,
}

pub struct Ticket<T> {
    receiver: Receiver<Result<T, JobError>>,
}

impl<T> Ticket<T> {
    pub fn wait(self) -> Result<T, JobError> {
        self.receiver.recv().unwrap_or(Err(JobError::PoolGone))
    }

    pub fn wait_for(&self, timeout: Duration) -> Option<Result<T, JobError>> {
        match self.receiver.recv_timeout(timeout) {
            Ok(result) => Some(result),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(Err(JobError::PoolGone)),
        }
    }
}

impl Pool {
    pub fn new(size: usize) -> Pool {
        let (sender, receiver) = mpsc::channel::<Message>();
        let receiver = Arc::new(Mutex::new(receiver));
        let workers = (0..size)
            .map(|id| {
                let receiver = Arc::clone(&receiver);
                thread::Builder::new()
                    .name(format!("worker-{id}"))
                    .spawn(move || {
                        let mut done = 0;
                        loop {
                            // The lock is held only while taking a message, not while running it.
                            let message = receiver.lock().unwrap().recv();
                            match message {
                                Ok(Message::Run(job)) => {
                                    job();
                                    done += 1;
                                }
                                Ok(Message::Stop) | Err(_) => return done,
                            }
                        }
                    })
                    .expect("the system can start a thread")
            })
            .collect();
        Pool { workers, sender }
    }

    pub fn submit<T, F>(&self, work: F) -> Ticket<T>
    where
        T: Send + 'static,
        F: FnOnce() -> T + Send + 'static,
    {
        let (result_sender, receiver) = mpsc::sync_channel(1);
        let job: Job = Box::new(move || {
            let outcome = panic::catch_unwind(AssertUnwindSafe(work)).map_err(|payload| {
                let text = payload
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| payload.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "unknown panic".to_string());
                JobError::Panicked(text)
            });
            // Nobody may be waiting any more; that is fine.
            let _ = result_sender.send(outcome);
        });
        let _ = self.sender.send(Message::Run(job));
        Ticket { receiver }
    }

    pub fn map<I, T, R, F>(&self, items: I, f: F) -> Vec<Result<R, JobError>>
    where
        I: IntoIterator<Item = T>,
        T: Send + 'static,
        R: Send + 'static,
        F: Fn(T) -> R + Send + Sync + 'static,
    {
        let f = Arc::new(f);
        let tickets: Vec<Ticket<R>> = items
            .into_iter()
            .map(|item| {
                let f = Arc::clone(&f);
                self.submit(move || f(item))
            })
            .collect();
        tickets.into_iter().map(Ticket::wait).collect()
    }

    /// Stops the workers after the jobs already sent and returns how many jobs each ran.
    pub fn shutdown(self) -> Vec<usize> {
        for _ in &self.workers {
            let _ = self.sender.send(Message::Stop);
        }
        self.workers.into_iter().map(|w| w.join().unwrap_or(0)).collect()
    }
}

fn count_words(text: &str) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for word in text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()) {
        *counts.entry(word.to_lowercase()).or_insert(0) += 1;
    }
    counts
}

fn make_text(paragraphs: usize) -> Vec<String> {
    let nouns = ["compiler", "agent", "program", "thread", "queue", "message", "error", "value"];
    let verbs = ["sends", "reads", "checks", "builds", "moves", "drops", "borrows"];
    let mut seed = 99u64;
    let mut next = move |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 40) as usize % n
    };
    (0..paragraphs)
        .map(|_| {
            let sentences = 3 + next(5);
            (0..sentences)
                .map(|_| format!("The {} {} the {}.", nouns[next(nouns.len())], verbs[next(verbs.len())], nouns[next(nouns.len())]))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

fn main() {
    // Panics inside jobs are expected below; keep their messages off stderr.
    panic::set_hook(Box::new(|_| {}));
    let pool = Pool::new(4);

    let squares = pool.map(1..=10u64, |n| n * n);
    println!("squares: {:?}", squares.iter().map(|r| r.as_ref().unwrap()).collect::<Vec<_>>());

    let fib = |n: u32| -> u64 {
        fn go(n: u32) -> u64 {
            if n < 2 { n as u64 } else { go(n - 1) + go(n - 2) }
        }
        go(n)
    };
    let tickets: Vec<(u32, Ticket<u64>)> = [30, 5, 25, 1, 20].into_iter().map(|n| (n, pool.submit(move || fib(n)))).collect();
    for (n, ticket) in tickets {
        println!("fib({n}) = {:?}", ticket.wait());
    }

    let risky = pool.map(vec![10i32, 0, -4, 7], |d| {
        if d < 0 {
            panic!("negative divisor {d}");
        }
        100 / d
    });
    for (input, outcome) in [10, 0, -4, 7].iter().zip(&risky) {
        match outcome {
            Ok(v) => println!("100 / {input} = {v}"),
            Err(JobError::Panicked(message)) => println!("100 / {input} panicked: {message}"),
            Err(other) => println!("100 / {input}: {other:?}"),
        }
    }
    println!("the pool still works after panics: {:?}", pool.submit(|| "yes").wait());

    let slow = pool.submit(|| {
        thread::sleep(Duration::from_millis(150));
        "finished"
    });
    println!("after 5 ms: {:?}", slow.wait_for(Duration::from_millis(5)));
    println!("after waiting: {:?}", slow.wait_for(Duration::from_secs(30)));

    // Word count: one job per paragraph, merged at the end.
    let paragraphs = make_text(400);
    let total_bytes: usize = paragraphs.iter().map(String::len).sum();
    let shared: Arc<Vec<String>> = Arc::new(paragraphs);
    let per_paragraph = pool.map(0..shared.len(), {
        let shared = Arc::clone(&shared);
        move |i| count_words(&shared[i])
    });
    let mut merged: BTreeMap<String, usize> = BTreeMap::new();
    for counts in per_paragraph {
        for (word, n) in counts.expect("counting does not panic") {
            *merged.entry(word).or_default() += n;
        }
    }
    let serial = count_words(&shared.join("\n"));
    assert!(merged.iter().all(|(w, n)| serial[w] == *n) && merged.len() == serial.len());
    let mut top: Vec<(&String, &usize)> = merged.iter().collect();
    top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    println!("{} bytes, {} different words, {} words in total", total_bytes, merged.len(), merged.values().sum::<usize>());
    for (word, n) in top.iter().take(5) {
        println!("  {word:<9}{n:>5}");
    }

    let shared_total = Arc::new(Mutex::new(0u64));
    let adders: Vec<Ticket<()>> = (1..=100u64)
        .map(|n| {
            let total = Arc::clone(&shared_total);
            pool.submit(move || *total.lock().unwrap() += n)
        })
        .collect();
    adders.into_iter().for_each(|t| t.wait().unwrap());
    println!("sum behind a mutex: {}", shared_total.lock().unwrap());

    let jobs_per_worker = pool.shutdown();
    println!("{} workers ran {} jobs", jobs_per_worker.len(), jobs_per_worker.iter().sum::<usize>());

    let small = Pool::new(1);
    let queued: Vec<Ticket<usize>> = (0..3).map(|i| small.submit(move || i * 10)).collect();
    let counts = small.shutdown();
    println!("jobs sent before shutdown still ran: {:?} {:?}", counts, queued.into_iter().map(|t| t.wait()).collect::<Vec<_>>());
    let (sender, receiver) = mpsc::channel::<Result<u8, JobError>>();
    drop(sender);
    println!("a ticket whose job is gone: {:?}", Ticket { receiver }.wait());
}
