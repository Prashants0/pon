use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EvKind {
    Arrive { job_id: usize, service: u64 },
    Depart { server: usize, job_id: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SimEvent {
    time: u64,
    seq: u64,
    kind: EvKind,
}

impl Ord for SimEvent {
    fn cmp(&self, other: &Self) -> Ordering {
        self.time.cmp(&other.time).then_with(|| self.seq.cmp(&other.seq))
    }
}

impl PartialOrd for SimEvent {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

struct Metrics {
    completed: usize,
    total_wait: u64,
    max_queue: usize,
    busy_time: Vec<u64>,
}

fn simulate_queue(num_servers: usize, jobs: &[(u64, u64)]) -> Metrics {
    let mut events = BinaryHeap::new();
    let mut seq = 0u64;
    for (id, &(arr, srv)) in jobs.iter().enumerate() {
        seq += 1;
        events.push(Reverse(SimEvent {
            time: arr,
            seq,
            kind: EvKind::Arrive { job_id: id, service: srv },
        }));
    }

    let mut server_free = vec![true; num_servers];
    let mut busy_time = vec![0u64; num_servers];
    let mut queue: VecDeque<(usize, u64, u64)> = VecDeque::new(); // (job_id, arr_time, service)
    let mut completed = 0usize;
    let mut total_wait = 0u64;
    let mut max_queue = 0usize;

    while let Some(Reverse(ev)) = events.pop() {
        match ev.kind {
            EvKind::Arrive { job_id, service } => {
                if let Some(s) = server_free.iter().position(|&f| f) {
                    server_free[s] = false;
                    busy_time[s] += service;
                    seq += 1;
                    events.push(Reverse(SimEvent {
                        time: ev.time + service,
                        seq,
                        kind: EvKind::Depart { server: s, job_id },
                    }));
                } else {
                    queue.push_back((job_id, ev.time, service));
                    max_queue = max_queue.max(queue.len());
                }
            }
            EvKind::Depart { server, .. } => {
                completed += 1;
                if let Some((next_id, arr_t, srv)) = queue.pop_front() {
                    total_wait += ev.time - arr_t;
                    busy_time[server] += srv;
                    seq += 1;
                    events.push(Reverse(SimEvent {
                        time: ev.time + srv,
                        seq,
                        kind: EvKind::Depart { server, job_id: next_id },
                    }));
                } else {
                    server_free[server] = true;
                }
            }
        }
    }

    Metrics { completed, total_wait, max_queue, busy_time }
}

fn main() {
    let mut jobs = Vec::new();
    let mut t = 0u64;
    for i in 0..25u64 {
        t += (i * 3 + 2) % 7 + 1;
        let service = (i * 5 + 3) % 11 + 4;
        jobs.push((t, service));
    }

    for servers in [1, 2, 3] {
        let m = simulate_queue(servers, &jobs);
        println!(
            "servers={servers} completed={} avg_wait={:.2} max_q={} busy={:?}",
            m.completed,
            m.total_wait as f64 / m.completed as f64,
            m.max_queue,
            m.busy_time
        );
    }
}
