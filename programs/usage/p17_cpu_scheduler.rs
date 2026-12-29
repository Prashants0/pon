use std::collections::VecDeque;

#[derive(Debug, Clone)]
struct Process {
    pid: u32,
    arrival: u32,
    burst: u32,
    remaining: u32,
    first_run: Option<u32>,
    finish: Option<u32>,
}

fn simulate_rr(mut procs: Vec<Process>, quantum: u32) -> Vec<Process> {
    procs.sort_by_key(|p| (p.arrival, p.pid));
    let n = procs.len();
    let mut ready: VecDeque<usize> = VecDeque::new();
    let mut time = 0u32;
    let mut next_arr = 0usize;
    let mut done = 0usize;

    while done < n {
        while next_arr < n && procs[next_arr].arrival <= time {
            ready.push_back(next_arr);
            next_arr += 1;
        }
        let Some(idx) = ready.pop_front() else {
            time = procs[next_arr].arrival;
            continue;
        };
        if procs[idx].first_run.is_none() {
            procs[idx].first_run = Some(time);
        }
        let slice = procs[idx].remaining.min(quantum);
        time += slice;
        procs[idx].remaining -= slice;

        while next_arr < n && procs[next_arr].arrival <= time {
            ready.push_back(next_arr);
            next_arr += 1;
        }

        if procs[idx].remaining == 0 {
            procs[idx].finish = Some(time);
            done += 1;
        } else {
            ready.push_back(idx);
        }
    }
    procs
}

fn simulate_sjf(mut procs: Vec<Process>) -> Vec<Process> {
    let n = procs.len();
    let mut completed = vec![false; n];
    let mut time = 0u32;
    let mut done = 0usize;

    while done < n {
        let candidate = (0..n)
            .filter(|&i| !completed[i] && procs[i].arrival <= time)
            .min_by_key(|&i| (procs[i].burst, procs[i].arrival, procs[i].pid));

        let Some(idx) = candidate else {
            let next_t = (0..n)
                .filter(|&i| !completed[i])
                .map(|i| procs[i].arrival)
                .min()
                .unwrap();
            time = next_t;
            continue;
        };

        procs[idx].first_run = Some(time);
        time += procs[idx].burst;
        procs[idx].remaining = 0;
        procs[idx].finish = Some(time);
        completed[idx] = true;
        done += 1;
    }
    procs
}

fn report(label: &str, procs: &[Process]) {
    let mut total_tat = 0u32;
    let mut total_wait = 0u32;
    let mut total_resp = 0u32;
    println!("=== {label} ===");
    for p in procs {
        let fin = p.finish.unwrap();
        let tat = fin - p.arrival;
        let wait = tat - p.burst;
        let resp = p.first_run.unwrap() - p.arrival;
        total_tat += tat;
        total_wait += wait;
        total_resp += resp;
        println!("P{}: arr={} burst={} fin={} tat={} wait={} resp={}", p.pid, p.arrival, p.burst, fin, tat, wait, resp);
    }
    let n = procs.len() as f64;
    println!(
        "avg tat={:.2} wait={:.2} resp={:.2}",
        total_tat as f64 / n,
        total_wait as f64 / n,
        total_resp as f64 / n
    );
}

fn main() {
    let workload = vec![
        Process { pid: 1, arrival: 0, burst: 8, remaining: 8, first_run: None, finish: None },
        Process { pid: 2, arrival: 1, burst: 4, remaining: 4, first_run: None, finish: None },
        Process { pid: 3, arrival: 2, burst: 9, remaining: 9, first_run: None, finish: None },
        Process { pid: 4, arrival: 3, burst: 5, remaining: 5, first_run: None, finish: None },
        Process { pid: 5, arrival: 10, burst: 2, remaining: 2, first_run: None, finish: None },
    ];
    report("RR(q=3)", &simulate_rr(workload.clone(), 3));
    report("SJF", &simulate_sjf(workload));
}
