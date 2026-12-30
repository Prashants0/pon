use std::cell::{LazyCell, OnceCell};

struct Config {
    host: String,
    port: u16,
    computed: OnceCell<String>,
}

impl Config {
    fn new(host: &str, port: u16) -> Self {
        Self {
            host: host.to_string(),
            port,
            computed: OnceCell::new(),
        }
    }

    fn endpoint(&self) -> &str {
        self.computed.get_or_init(|| {
            println!("computing endpoint");
            format!("{}:{}", self.host, self.port)
        })
    }
}

fn default_table() -> Vec<i32> {
    println!("building default table");
    vec![2, 3, 5, 7, 11]
}

fn main() {
    let mut cfg = Config::new("localhost", 8080);
    println!("before: {:?} get={:?}", cfg.computed, cfg.computed.get());
    println!("ep1={}", cfg.endpoint());
    println!("ep2={}", cfg.endpoint());
    println!("after: {:?}", cfg.computed);
    if let Some(ep) = cfg.computed.get_mut() {
        ep.push_str("/v1");
    }
    println!("mutated={:?}", cfg.computed.get());
    let taken = cfg.computed.take();
    println!("taken={taken:?} now={:?}", cfg.computed);

    let cell = OnceCell::new();
    println!("set1={:?} set2={:?}", cell.set(100), cell.set(200));
    let cloned = cell.clone();
    println!("eq={} into={:?}", cell == cloned, cloned.into_inner());
    let from_val = OnceCell::from(String::from("ready"));
    println!("from={:?}", from_val);

    let primes = LazyCell::new(default_table);
    println!("primes before: {:?}", primes);
    println!("count={} sum={}", primes.len(), primes.iter().sum::<i32>());
    println!("primes after: {:?}", primes);

    let mut counts: LazyCell<Vec<usize>> = LazyCell::default();
    println!("counts before: {:?}", counts);
    counts.push(4);
    LazyCell::force_mut(&mut counts).push(9);
    println!("counts after: {:?} len={}", *counts, counts.len());

    let scale = 3;
    let derived = LazyCell::new(move || scale * 14);
    println!("derived={} {:?}", *derived, derived);
}
