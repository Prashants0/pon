// Reads access log lines, borrowing from the text, and reports counts, percentiles and a histogram.
use std::collections::{BTreeMap, HashMap};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Method {
    Get,
    Post,
    Put,
    Delete,
}

#[derive(Debug, Clone, PartialEq)]
struct Record<'a> {
    seconds: u32,
    method: Method,
    path: &'a str,
    query: Option<&'a str>,
    status: u16,
    millis: f64,
    bytes: u64,
}

#[derive(Debug, PartialEq)]
enum LineError<'a> {
    Fields(usize),
    Time(&'a str),
    Method(&'a str),
    Number { field: &'static str, text: &'a str },
}

impl fmt::Display for LineError<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LineError::Fields(n) => write!(f, "{n} fields instead of 6"),
            LineError::Time(t) => write!(f, "bad time `{t}`"),
            LineError::Method(m) => write!(f, "unknown method `{m}`"),
            LineError::Number { field, text } => write!(f, "{field} `{text}` is not a number"),
        }
    }
}

fn parse_time(text: &str) -> Option<u32> {
    let mut parts = text.splitn(3, ':').map(|p| p.parse::<u32>().ok());
    let (h, m, s) = (parts.next()??, parts.next()??, parts.next()??);
    (h < 24 && m < 60 && s < 60).then_some(h * 3600 + m * 60 + s)
}

fn parse_line(line: &str) -> Result<Record<'_>, LineError<'_>> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    let &[time, method, target, status, duration, bytes] = fields.as_slice() else {
        return Err(LineError::Fields(fields.len()));
    };
    let method = match method {
        "GET" => Method::Get,
        "POST" => Method::Post,
        "PUT" => Method::Put,
        "DELETE" => Method::Delete,
        other => return Err(LineError::Method(other)),
    };
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (target, None),
    };
    Ok(Record {
        seconds: parse_time(time).ok_or(LineError::Time(time))?,
        method,
        path,
        query,
        status: status.parse().map_err(|_| LineError::Number { field: "status", text: status })?,
        millis: duration.trim_end_matches("ms").parse().map_err(|_| LineError::Number { field: "duration", text: duration })?,
        bytes: if bytes == "-" { 0 } else { bytes.parse().map_err(|_| LineError::Number { field: "bytes", text: bytes })? },
    })
}

/// The first two parts of a path, with numbers replaced: `/users/17/orders` is counted as `/users/:id`.
fn route(path: &str) -> String {
    path.split('/').filter(|p| !p.is_empty()).take(2).map(|part| if part.bytes().all(|b| b.is_ascii_digit()) { ":id" } else { part }).fold(String::new(), |acc, p| acc + "/" + p)
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let rank = p / 100.0 * (sorted.len() - 1) as f64;
    let (low, high) = (rank.floor() as usize, rank.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (rank - low as f64)
}

#[derive(Default)]
struct RouteStats {
    count: usize,
    errors: usize,
    times: Vec<f64>,
    bytes: u64,
}

fn human(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 { format!("{bytes} B") } else { format!("{value:.1} {}", UNITS[unit]) }
}

fn clock(seconds: u32) -> String {
    format!("{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

fn histogram(times: &[f64], edges: &[f64]) -> Vec<(String, usize)> {
    let mut buckets = vec![0usize; edges.len() + 1];
    for &t in times {
        buckets[edges.partition_point(|&e| e <= t)] += 1;
    }
    let label = |i: usize| match (i.checked_sub(1).map(|j| edges[j]), edges.get(i)) {
        (None, Some(hi)) => format!("< {hi}"),
        (Some(lo), Some(hi)) => format!("{lo} - {hi}"),
        (Some(lo), None) => format!(">= {lo}"),
        (None, None) => "all".to_string(),
    };
    buckets.into_iter().enumerate().map(|(i, n)| (label(i), n)).collect()
}

const LOG: &str = "\
09:00:01 GET /index.html 200 12.5ms 5120
09:00:01 GET /api/users/17 200 48ms 312
09:00:02 POST /api/users 201 130.25ms 98
09:00:03 GET /api/users/17/orders?page=2&size=50 200 95ms 20480
09:00:03 GET /static/app.js 304 2ms -
09:00:04 GET /api/users/404 404 7ms 45
09:00:05 DELETE /api/users/9 403 5ms 60
malformed line here
09:00:06 PATCH /api/users/9 200 5ms 60
09:00:07 GET /api/orders/1001 500 1502ms 0
09:00:08 PUT /api/orders/1001 200 77ms 150
09:61:00 GET / 200 1ms 1
09:00:09 GET /api/orders?status=open 200 310.5ms 1048576
09:00:09 GET /index.html 200 11ms 5120
09:00:10 GET /api/users/18 200 fast 300
09:00:11 GET /api/users/18 200 52ms 3xx
09:00:15 GET /static/logo.png 200 9ms 3145728
09:01:40 GET /api/orders/7 502 2040ms 0
09:02:00 POST /api/orders 201 240ms 512
";

fn main() {
    let mut records = Vec::new();
    for (n, line) in LOG.lines().enumerate() {
        match parse_line(line) {
            Ok(r) => records.push(r),
            Err(e) => println!("line {}: {e}", n + 1),
        }
    }
    let (first, last) = (records.first().unwrap().seconds, records.last().unwrap().seconds);
    println!("{} requests from {} to {} ({:.2} per second)", records.len(), clock(first), clock(last), records.len() as f64 / (last - first) as f64);

    let mut routes: BTreeMap<String, RouteStats> = BTreeMap::new();
    let mut methods: HashMap<Method, usize> = HashMap::new();
    let mut classes = [0usize; 6];
    for r in &records {
        let stats = routes.entry(route(r.path)).or_default();
        stats.count += 1;
        stats.errors += usize::from(r.status >= 400);
        stats.times.push(r.millis);
        stats.bytes += r.bytes;
        *methods.entry(r.method).or_insert(0) += 1;
        classes[(r.status / 100) as usize] += 1;
    }
    println!("{:<16}{:>5}{:>5}{:>10}{:>10}{:>11}", "route", "n", "err", "median", "p90", "bytes");
    for (route, stats) in &mut routes {
        stats.times.sort_by(f64::total_cmp);
        println!("{route:<16}{:>5}{:>5}{:>10.1}{:>10.1}{:>11}", stats.count, stats.errors, percentile(&stats.times, 50.0), percentile(&stats.times, 90.0), human(stats.bytes));
    }
    let mut methods: Vec<(Method, usize)> = methods.into_iter().collect();
    methods.sort();
    println!("methods: {methods:?}");
    let by_class: Vec<String> = classes.iter().enumerate().filter(|(_, n)| **n > 0).map(|(c, n)| format!("{c}xx: {n}")).collect();
    println!("status: {}", by_class.join(", "));

    let mut all: Vec<f64> = records.iter().map(|r| r.millis).collect();
    all.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mean = all.iter().sum::<f64>() / all.len() as f64;
    println!("times: min {} mean {mean:.2} p50 {:.2} p95 {:.2} p99 {:.2} max {}", all[0], percentile(&all, 50.0), percentile(&all, 95.0), percentile(&all, 99.0), all[all.len() - 1]);
    for (label, n) in histogram(&all, &[10.0, 50.0, 100.0, 500.0, 1000.0]) {
        println!("{label:>12} | {:<8} {n}", "#".repeat(n));
    }
    let slowest = records.iter().max_by(|a, b| a.millis.total_cmp(&b.millis)).unwrap();
    println!("slowest: {:?} {} at {} with {}", slowest.method, slowest.path, clock(slowest.seconds), slowest.status);
    let queries: Vec<(&str, Vec<(&str, &str)>)> = records.iter().filter_map(|r| Some((r.path, r.query?.split('&').filter_map(|kv| kv.split_once('=')).collect()))).collect();
    println!("queries: {queries:?}");
    let total: u64 = records.iter().map(|r| r.bytes).sum();
    println!("sent {} in all; {:?} {:?}", human(total), percentile(&[], 50.0).is_nan(), histogram(&[], &[]));
}
