// A simulated job scheduler: a priority queue with an ordering of its own, deadlines, retries and a report.
use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BinaryHeap};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Priority {
    Low,
    Normal,
    High,
    Urgent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Job {
    id: u32,
    name: String,
    priority: Priority,
    arrival: u32,
    duration: u32,
    deadline: Option<u32>,
    fails_first: u8,
}

/// What the queue compares: higher priority first, then the earlier deadline, then the earlier arrival, then the id.
#[derive(Debug, PartialEq, Eq)]
struct Queued {
    job: Job,
    attempt: u8,
    ready_at: u32,
}

impl Ord for Queued {
    fn cmp(&self, other: &Self) -> Ordering {
        self.job
            .priority
            .cmp(&other.job.priority)
            .then_with(|| other.job.deadline.unwrap_or(u32::MAX).cmp(&self.job.deadline.unwrap_or(u32::MAX)))
            .then_with(|| other.ready_at.cmp(&self.ready_at))
            .then_with(|| other.job.id.cmp(&self.job.id))
    }
}

impl PartialOrd for Queued {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Outcome {
    Done { finished: u32, waited: u32, attempts: u8 },
    Late { finished: u32, by: u32 },
    GaveUp { attempts: u8 },
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Outcome::Done { finished, waited, attempts: 1 } => write!(f, "done at {finished} after waiting {waited}"),
            Outcome::Done { finished, waited, attempts } => write!(f, "done at {finished} after waiting {waited} ({attempts} attempts)"),
            Outcome::Late { finished, by } => write!(f, "LATE by {by}, finished at {finished}"),
            Outcome::GaveUp { attempts } => write!(f, "gave up after {attempts} attempts"),
        }
    }
}

struct Scheduler {
    workers: Vec<Option<(Queued, u32)>>,
    queue: BinaryHeap<Queued>,
    waiting: BinaryHeap<Reverse<(u32, u32, u8)>>,
    parked: BTreeMap<u32, Job>,
    results: BTreeMap<u32, (String, Outcome)>,
    busy_time: u32,
    max_attempts: u8,
}

impl Scheduler {
    fn new(workers: usize, max_attempts: u8) -> Self {
        Scheduler { workers: (0..workers).map(|_| None).collect(), queue: BinaryHeap::new(), waiting: BinaryHeap::new(), parked: BTreeMap::new(), results: BTreeMap::new(), busy_time: 0, max_attempts }
    }

    fn finish(&mut self, now: u32) {
        for slot in &mut self.workers {
            let Some((queued, end)) = slot.take_if(|(_, end)| *end <= now) else { continue };
            let Queued { job, attempt, .. } = queued;
            if attempt <= job.fails_first {
                if attempt >= self.max_attempts {
                    self.results.insert(job.id, (job.name, Outcome::GaveUp { attempts: attempt }));
                } else {
                    // Tried again later, a little longer after each failure.
                    self.waiting.push(Reverse((end + 2 * attempt as u32, job.id, attempt + 1)));
                    self.parked.insert(job.id, job);
                }
                continue;
            }
            let outcome = match job.deadline {
                Some(d) if end > d => Outcome::Late { finished: end, by: end - d },
                _ => Outcome::Done { finished: end, waited: end - job.arrival - job.duration * attempt as u32, attempts: attempt },
            };
            self.results.insert(job.id, (job.name, outcome));
        }
    }

    fn wake(&mut self, now: u32) {
        while let Some(Reverse((at, id, attempt))) = self.waiting.peek().copied() {
            if at > now {
                break;
            }
            self.waiting.pop();
            if let Some(job) = self.parked.remove(&id) {
                self.queue.push(Queued { job, attempt, ready_at: at });
            }
        }
    }

    fn assign(&mut self, now: u32) {
        for (n, slot) in self.workers.iter_mut().enumerate() {
            if slot.is_some() {
                continue;
            }
            let Some(next) = self.queue.pop() else { break };
            println!("t={now:>3} worker {n} takes #{} {} ({:?}, attempt {})", next.job.id, next.job.name, next.job.priority, next.attempt);
            let end = now + next.job.duration;
            self.busy_time += next.job.duration;
            *slot = Some((next, end));
        }
    }

    fn idle(&self) -> bool {
        self.queue.is_empty() && self.waiting.is_empty() && self.workers.iter().all(Option::is_none)
    }

    fn run(&mut self, mut jobs: Vec<Job>) -> u32 {
        jobs.sort_by_key(|j| Reverse(j.arrival));
        let mut now = 0;
        loop {
            self.finish(now);
            self.wake(now);
            while jobs.last().is_some_and(|j| j.arrival <= now) {
                let job = jobs.pop().unwrap();
                self.queue.push(Queued { ready_at: job.arrival, job, attempt: 1 });
            }
            self.assign(now);
            if jobs.is_empty() && self.idle() {
                return now;
            }
            now += 1;
        }
    }
}

fn parse_job(id: u32, line: &str) -> Result<Job, String> {
    let fields: Vec<&str> = line.split(';').map(str::trim).collect();
    let [name, priority, arrival, duration, rest @ ..] = fields.as_slice() else {
        return Err(format!("job {id}: expected `name; priority; arrival; duration`"));
    };
    let priority = match *priority {
        "low" => Priority::Low,
        "normal" => Priority::Normal,
        "high" => Priority::High,
        "urgent" => Priority::Urgent,
        other => return Err(format!("job {id}: unknown priority `{other}`")),
    };
    let number = |what: &str, text: &str| text.parse::<u32>().map_err(|e| format!("job {id}: {what} `{text}`: {e}"));
    let mut job = Job { id, name: name.to_string(), priority, arrival: number("arrival", arrival)?, duration: number("duration", duration)?, deadline: None, fails_first: 0 };
    for extra in rest {
        match extra.split_once('=') {
            Some(("deadline", v)) => job.deadline = Some(number("deadline", v)?),
            Some(("fails", v)) => job.fails_first = number("fails", v)? as u8,
            _ => return Err(format!("job {id}: unknown option `{extra}`")),
        }
    }
    Ok(job)
}

const JOBS: &str = "backup; low; 0; 8
report; normal; 0; 3; deadline=6
deploy; high; 1; 4; fails=1
index; normal; 2; 5
alert; urgent; 3; 1; deadline=5
mail; low; 3; 2; deadline=9
resize; normal; 4; 2; fails=5
audit; high; 9; 3; deadline=14
cleanup; low; 30; 1
broken; fast; 1; 1
short; normal; x; 1
odd; normal; 1; 1; colour=red";

fn main() {
    let mut jobs = Vec::new();
    for (i, line) in JOBS.lines().enumerate() {
        match parse_job(i as u32 + 1, line) {
            Ok(job) => jobs.push(job),
            Err(e) => println!("skipped: {e}"),
        }
    }
    let total_work: u32 = jobs.iter().map(|j| j.duration).sum();
    let mut scheduler = Scheduler::new(2, 3);
    let end = scheduler.run(jobs);
    println!("finished at t={end}; {total_work} units of work planned, {} done by 2 workers ({:.0}% busy)", scheduler.busy_time, scheduler.busy_time as f64 * 100.0 / (2.0 * end as f64));
    for (id, (name, outcome)) in &scheduler.results {
        println!("#{id} {name:<8} {outcome}");
    }
    let late = scheduler.results.values().filter(|(_, o)| matches!(o, Outcome::Late { .. })).count();
    let waits: Vec<u32> = scheduler.results.values().filter_map(|(_, o)| if let Outcome::Done { waited, .. } = o { Some(*waited) } else { None }).collect();
    println!("{late} late; longest wait {:?}; mean wait {:.2}", waits.iter().max(), waits.iter().sum::<u32>() as f64 / waits.len() as f64);
    let mut heap: BinaryHeap<Queued> = BinaryHeap::new();
    for (id, p, d) in [(1, Priority::Low, None), (2, Priority::High, Some(9)), (3, Priority::High, Some(4)), (4, Priority::High, None), (5, Priority::Urgent, Some(99))] {
        heap.push(Queued { job: Job { id, name: String::new(), priority: p, arrival: 0, duration: 1, deadline: d, fails_first: 0 }, attempt: 1, ready_at: 0 });
    }
    println!("order of the queue: {:?}", std::iter::from_fn(|| heap.pop()).map(|q| q.job.id).collect::<Vec<_>>());
}
