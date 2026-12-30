//! A pool of threads with channels, a shared cache and statistics.
use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, OnceLock, RwLock};
use std::thread::{self, JoinHandle};

type Job = Box<dyn FnOnce(usize) + Send + 'static>;
enum Message { Run(Job), Stop }

pub struct Pool { sender: Sender<Message>, workers: Vec<Option<JoinHandle<usize>>> }
impl Pool {
    pub fn new(size: usize) -> Pool {
        let (sender, receiver) = mpsc::channel();
        let receiver = Arc::new(Mutex::new(receiver));
        let workers = (0..size).map(|id| { let r = Arc::clone(&receiver); Some(thread::Builder::new().name(format!("worker-{id}")).spawn(move || Self::work(id, &r)).expect("spawn")) }).collect();
        Pool { sender, workers }
    }
    fn work(id: usize, jobs: &Mutex<Receiver<Message>>) -> usize {
        let mut done = 0;
        loop {
            let m = jobs.lock().unwrap().recv();
            match m { Ok(Message::Run(job)) => { job(id); done += 1; } Ok(Message::Stop) | Err(_) => break done }
        }
    }
    pub fn run<F>(&self, f: F) where F: FnOnce(usize) + Send + 'static { self.sender.send(Message::Run(Box::new(f))).expect("the workers live"); }
    pub fn map<T, R, F>(&self, items: Vec<T>, f: F) -> Vec<R> where T: Send + 'static, R: Send + 'static, F: Fn(T) -> R + Send + Sync + 'static {
        let (tx, rx) = mpsc::channel();
        let f = Arc::new(f);
        let n = items.len();
        for (i, item) in items.into_iter().enumerate() { let (tx, f) = (tx.clone(), f.clone()); self.run(move |_| { let _ = tx.send((i, f(item))); }); }
        drop(tx);
        let mut out: Vec<Option<R>> = std::iter::repeat_with(|| None).take(n).collect();
        for (i, r) in rx { out[i] = Some(r); }
        out.into_iter().map(|r| r.expect("each job answers")).collect()
    }
    pub fn finish(mut self) -> usize { self.stop() }
    fn stop(&mut self) -> usize {
        for _ in &self.workers { let _ = self.sender.send(Message::Stop); }
        self.workers.iter_mut().filter_map(Option::take).map(|w| w.join().unwrap()).sum()
    }
}
impl Drop for Pool { fn drop(&mut self) { self.stop(); } }

#[derive(Default)]
struct Cache { map: RwLock<HashMap<u64, u64>>, hits: AtomicUsize, misses: AtomicUsize }
impl Cache {
    fn get(&self, key: u64, make: impl FnOnce(u64) -> u64) -> u64 {
        if let Some(v) = self.map.read().unwrap().get(&key) { self.hits.fetch_add(1, Ordering::Relaxed); return *v; }
        self.misses.fetch_add(1, Ordering::Relaxed);
        *self.map.write().unwrap().entry(key).or_insert_with(|| make(key))
    }
}
impl fmt::Display for Cache { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{} asked, {} kept", self.hits.load(Ordering::SeqCst) + self.misses.load(Ordering::SeqCst), self.map.read().unwrap().len()) } }

struct Gate { open: Mutex<bool>, changed: Condvar }
impl Gate {
    const fn new() -> Self { Gate { open: Mutex::new(false), changed: Condvar::new() } }
    fn wait(&self) { let mut g = self.open.lock().unwrap(); while !*g { g = self.changed.wait(g).unwrap(); } }
    fn open(&self) { *self.open.lock().unwrap() = true; self.changed.notify_all(); }
}

fn settings() -> &'static HashMap<&'static str, usize> { static S: OnceLock<HashMap<&'static str, usize>> = OnceLock::new(); S.get_or_init(|| HashMap::from([("workers", 4), ("items", 50)])) }

fn steps(mut n: u64) -> u64 { let mut k = 0; while n != 1 { n = if n % 2 == 0 { n / 2 } else { 3 * n + 1 }; k += 1; } k }

fn main() {
    let pool = Pool::new(settings()["workers"]);
    let words: Vec<String> = "many hands make light work".split(' ').map(String::from).collect();
    println!("{:?}", pool.map(words, |w| w.chars().rev().collect::<String>()));
    let cache = Arc::new(Cache::default());
    let c = Arc::clone(&cache);
    let result = pool.map((0..settings()["items"] as u64).map(|i| i % 10 + 1).collect(), move |n| c.get(n, steps));
    println!("{} {:?} {cache}", result.iter().sum::<u64>(), &result[..10]);
    static GATE: Gate = Gate::new();
    static STARTED: AtomicBool = AtomicBool::new(false);
    let waiting = thread::spawn(|| { GATE.wait(); STARTED.load(Ordering::Acquire) });
    STARTED.store(true, Ordering::Release);
    GATE.open();
    println!("{}", waiting.join().unwrap());
    println!("{} jobs", pool.finish());
    let data: Vec<u32> = (1..=1000).collect();
    let total = AtomicUsize::new(0);
    let largest = thread::scope(|s| {
        let hs: Vec<_> = data.chunks(300).map(|c| { let total = &total; s.spawn(move || { total.fetch_add(c.iter().sum::<u32>() as usize, Ordering::Relaxed); c.iter().max().copied() }) }).collect();
        hs.into_iter().filter_map(|h| h.join().unwrap()).collect::<Vec<_>>()
    });
    println!("{} {largest:?}", total.into_inner());
    let failed = thread::Builder::new().name("bad".into()).spawn(|| if settings().len() == 2 { Err("refused".to_string()) } else { Ok(thread::current().name().map(str::to_owned)) }).unwrap().join().unwrap();
    println!("{failed:?}");
}
