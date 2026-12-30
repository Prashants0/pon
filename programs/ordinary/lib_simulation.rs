use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, VecDeque};
use std::fmt;
use std::rc::Rc;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct CustomerId(u32);
#[derive(Debug, Clone, PartialEq)]
enum Event { Arrive(CustomerId), Finish { desk: usize, who: CustomerId }, Close }
#[derive(Debug)]
struct Planned { at: Duration, seq: u64, event: Event }
impl PartialEq for Planned { fn eq(&self, o: &Self) -> bool { self.cmp(o) == Ordering::Equal } }
impl Eq for Planned {}
impl PartialOrd for Planned { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
impl Ord for Planned { fn cmp(&self, o: &Self) -> Ordering { o.at.cmp(&self.at).then(o.seq.cmp(&self.seq)) } }

#[derive(Default)]
struct Clock { now: Duration, seq: u64, plan: BinaryHeap<Planned> }
impl Clock {
    fn after(&mut self, d: Duration, event: Event) { self.seq += 1; self.plan.push(Planned { at: self.now + d, seq: self.seq, event }) }
    fn next(&mut self) -> Option<Event> { let p = self.plan.pop()?; debug_assert!(p.at >= self.now); self.now = p.at; Some(p.event) }
}
struct Random { state: [u64; 2] }
impl Random {
    fn new(seed: u64) -> Self { Random { state: [seed ^ 0x9E37_79B9_7F4A_7C15, seed.rotate_left(17) | 1] } }
    fn bits(&mut self) -> u64 { let [mut a, b] = self.state; let out = a.wrapping_add(b); a ^= a << 23; self.state = [b, a ^ b ^ (a >> 17) ^ (b >> 26)]; out }
    fn unit(&mut self) -> f64 { (self.bits() >> 11) as f64 / (1u64 << 53) as f64 }
    fn between(&mut self, r: std::ops::Range<u64>) -> u64 { r.start + self.bits() % (r.end - r.start) }
    fn exp(&mut self, mean: Duration) -> Duration { mean.mul_f64(-(1.0 - self.unit()).ln()) }
    fn shuffle<T>(&mut self, xs: &mut [T]) { for i in (1..xs.len()).rev() { xs.swap(i, self.between(0..i as u64 + 1) as usize) } }
}
trait Observer { fn on(&mut self, now: Duration, e: &Event, waiting: usize); fn report(&self) -> String; }
#[derive(Default)]
struct Waits { since: HashMap<CustomerId, Duration>, times: Vec<Duration> }
impl Observer for Waits {
    fn on(&mut self, now: Duration, e: &Event, _: usize) { match e { Event::Arrive(c) => { self.since.insert(*c, now); } Event::Finish { who, .. } => self.times.extend(self.since.remove(who).map(|s| now - s)), Event::Close => {} } }
    fn report(&self) -> String { let total: Duration = self.times.iter().sum(); let n = self.times.len() as u32; format!("{n} served, {:.2?} on average, {:.1?} at most, {} left", total.checked_div(n).unwrap_or_default(), self.times.iter().max().copied().unwrap_or_default(), self.since.len()) }
}
struct Longest(usize, Duration);
impl Observer for Longest { fn on(&mut self, now: Duration, _: &Event, w: usize) { if w > self.0 { *self = Longest(w, now) } } fn report(&self) -> String { format!("longest queue {} at {:?}", self.0, self.1) } }

struct Shared(Rc<RefCell<Waits>>); impl Observer for Shared { fn on(&mut self, now: Duration, e: &Event, w: usize) { self.0.borrow_mut().on(now, e, w) } fn report(&self) -> String { self.0.borrow().report() } }
struct Bank { desks: Vec<Option<CustomerId>>, queue: VecDeque<CustomerId>, open: bool, watchers: Vec<Rc<RefCell<Box<dyn Observer>>>>, served: Vec<u32> }
impl Bank {
    fn new(desks: usize) -> Self { Bank { desks: vec![None; desks], queue: VecDeque::new(), open: true, watchers: vec![], served: vec![0; desks] } }
    fn seat(&mut self, clock: &mut Clock, rnd: &mut Random) {
        while let Some(desk) = self.desks.iter().position(Option::is_none) {
            let Some(who) = self.queue.pop_front() else { break };
            self.desks[desk] = Some(who);
            clock.after(Duration::from_millis(rnd.between(2_000..9_000)), Event::Finish { desk, who });
        }
    }
    fn run(&mut self, clock: &mut Clock, rnd: &mut Random, mean: Duration) {
        while let Some(e) = clock.next() {
            match &e {
                Event::Arrive(c @ CustomerId(n)) if self.open => { self.queue.push_back(*c); let d = rnd.exp(mean); clock.after(d, Event::Arrive(CustomerId(n + 1))); }
                Event::Arrive(_) => continue,
                Event::Finish { desk, who } => { assert_eq!(self.desks[*desk].take(), Some(*who)); self.served[*desk] += 1; }
                Event::Close => self.open = false,
            }
            self.seat(clock, rnd);
            for w in &self.watchers { w.borrow_mut().on(clock.now, &e, self.queue.len()) }
        }
    }
}
impl fmt::Display for Bank { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.debug_map().entries(self.served.iter().enumerate().map(|(i, n)| (format!("desk {i}"), n))).finish() } }

fn main() {
    for (desks, mean) in [(1, 6.0), (2, 2.5), (3, 1.5)] {
        let (mut clock, mut rnd) = (Clock::default(), Random::new(desks as u64));
        let mut bank = Bank::new(desks);
        let waits = Rc::new(RefCell::new(Waits::default()));
        bank.watchers = vec![Rc::new(RefCell::new(Box::new(Shared(waits.clone())))), Rc::new(RefCell::new(Box::new(Longest(0, Duration::ZERO))))];
        clock.after(Duration::ZERO, Event::Arrive(CustomerId(1)));
        clock.after(Duration::from_secs(120), Event::Close);
        bank.run(&mut clock, &mut rnd, Duration::from_secs_f64(mean));
        println!("{desks}: {bank} until {:?}", clock.now);
        for w in &bank.watchers { println!("   {}", w.borrow().report()) }
        let w = waits.borrow(); let mut ms: Vec<u128> = w.times.iter().map(Duration::as_millis).collect(); ms.sort_unstable(); ms.dedup(); println!("   {:?} {:?}", ms.first(), &ms[ms.len().saturating_sub(3)..]);
    }
    let mut r = Random::new(7); let mut deck: Vec<u8> = (1..=12).collect(); r.shuffle(&mut deck); println!("{deck:?}");
    let pi = (0..20_000).filter(|_| r.unit().hypot(r.unit()) <= 1.0).count() as f64 / 5_000.0; println!("{pi}");
    let mut c = Clock::default(); for (i, s) in [3, 1, 2, 1].into_iter().enumerate() { c.after(Duration::from_secs(s), Event::Arrive(CustomerId(i as u32))) }
    println!("{:?}", c.plan.peek().map(|p| (p.at, p.seq))); println!("{:?}", c.plan.into_sorted_vec().iter().map(|p| p.seq).collect::<Vec<_>>());
}
