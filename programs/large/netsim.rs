//! Discrete event simulation of a packet network: hosts, switches with queues, lossy links,
//! a stop-and-wait and a sliding window protocol, and statistics.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet, VecDeque};
use std::fmt::{self, Display};
use std::ops::{Add, Sub};
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
struct Time(u64);

impl Time {
    const ZERO: Time = Time(0);

    fn from_millis(ms: u64) -> Time {
        Time(ms * 1000)
    }

    fn since(self, earlier: Time) -> Option<Time> {
        self.0.checked_sub(earlier.0).map(Time)
    }
}

impl Add for Time {
    type Output = Time;

    fn add(self, rhs: Time) -> Time {
        Time(self.0 + rhs.0)
    }
}

impl Sub for Time {
    type Output = Time;

    fn sub(self, rhs: Time) -> Time {
        Time(self.0.saturating_sub(rhs.0))
    }
}

impl Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{:03}ms", self.0 / 1000, self.0 % 1000)
    }
}

/// Random numbers that are the same in every run (splitmix64).
#[derive(Debug, Clone)]
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 32) * n >> 32
    }

    fn chance(&mut self, p: f64) -> bool {
        ((self.next() >> 11) as f64) / ((1u64 << 53) as f64) < p
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct NodeId(u32);

impl Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "n{}", self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Body {
    Data { seq: u32 },
    Ack { next: u32 },
    Ping(Time),
    Pong(Time),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Packet {
    id: u64,
    from: NodeId,
    to: NodeId,
    flow: u16,
    size: u32,
    ttl: u8,
    body: Body,
}

#[derive(Debug)]
enum EventKind {
    Arrive { node: NodeId, packet: Packet },
    LinkFree { link: usize },
    Timer { node: NodeId, token: u64 },
}

#[derive(Debug)]
struct Event {
    at: Time,
    order: u64,
    kind: EventKind,
}

impl PartialEq for Event {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Event {}

impl PartialOrd for Event {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Reversed, because the heap gives the largest first.
impl Ord for Event {
    fn cmp(&self, other: &Self) -> Ordering {
        other.at.cmp(&self.at).then_with(|| other.order.cmp(&self.order))
    }
}

#[derive(Debug, Clone, Copy)]
struct LinkSpec {
    latency: Time,
    bytes_per_ms: u32,
    loss: f64,
    queue: usize,
}

impl Default for LinkSpec {
    fn default() -> Self {
        LinkSpec { latency: Time::from_millis(5), bytes_per_ms: 1000, loss: 0.0, queue: 16 }
    }
}

struct Link {
    from: NodeId,
    to: NodeId,
    spec: LinkSpec,
    waiting: VecDeque<Packet>,
    busy: bool,
    carried: u64,
}

// ------------------------------------------------------------------ nodes --

/// What a node may do while it handles an event. Effects are applied afterwards.
struct Context<'a> {
    now: Time,
    me: NodeId,
    rng: &'a mut Rng,
    actions: Vec<Action>,
}

enum Action {
    Send { to: NodeId, flow: u16, size: u32, body: Body },
    Timer { after: Time, token: u64 },
    Finished(u16),
}

impl Context<'_> {
    fn send(&mut self, to: NodeId, flow: u16, size: u32, body: Body) {
        self.actions.push(Action::Send { to, flow, size, body });
    }

    fn timer(&mut self, after: Time, token: u64) {
        self.actions.push(Action::Timer { after, token });
    }
}

trait Agent {
    fn start(&mut self, ctx: &mut Context);
    fn receive(&mut self, packet: &Packet, ctx: &mut Context);

    fn timeout(&mut self, _token: u64, _ctx: &mut Context) {}

    fn report(&self) -> String;
}

/// Sends a fixed number of packets with a window; a window of one is stop-and-wait.
struct Sender {
    to: NodeId,
    flow: u16,
    total: u32,
    window: u32,
    base: u32,
    next: u32,
    timeout: Time,
    epoch: u64,
    resent: u32,
    adaptive: bool,
}

impl Sender {
    fn new(to: NodeId, flow: u16, total: u32, window: u32) -> Self {
        Sender {
            to,
            flow,
            total,
            window,
            base: 0,
            next: 0,
            timeout: Time::from_millis(60),
            epoch: 0,
            resent: 0,
            adaptive: false,
        }
    }

    fn adaptive(self) -> Self {
        Sender { adaptive: true, ..self }
    }

    fn fill(&mut self, ctx: &mut Context) {
        while self.next < self.total && self.next < self.base + self.window {
            ctx.send(self.to, self.flow, 1000, Body::Data { seq: self.next });
            self.next += 1;
        }
        if self.base < self.total {
            self.epoch += 1;
            ctx.timer(self.timeout, self.epoch);
        }
    }
}

impl Agent for Sender {
    fn start(&mut self, ctx: &mut Context) {
        self.fill(ctx);
    }

    fn receive(&mut self, packet: &Packet, ctx: &mut Context) {
        let Body::Ack { next } = packet.body else { return };
        if next <= self.base {
            return;
        }
        self.base = next;
        if self.adaptive {
            self.window = (self.window + 1).min(32);
        }
        if self.base == self.total {
            ctx.actions.push(Action::Finished(self.flow));
        } else {
            self.fill(ctx);
        }
    }

    fn timeout(&mut self, token: u64, ctx: &mut Context) {
        if token != self.epoch || self.base >= self.total {
            return;
        }
        self.resent += self.next - self.base;
        self.next = self.base;
        if self.adaptive {
            self.window = (self.window / 2).max(1);
        }
        self.fill(ctx);
    }

    fn report(&self) -> String {
        format!("sent {}/{} window {} resent {}", self.base, self.total, self.window, self.resent)
    }
}

#[derive(Default)]
struct Receiver {
    expected: HashMap<u16, u32>,
    early: HashSet<(u16, u32)>,
    duplicates: u32,
}

impl Agent for Receiver {
    fn start(&mut self, _: &mut Context) {}

    fn receive(&mut self, packet: &Packet, ctx: &mut Context) {
        match packet.body {
            Body::Data { seq } => {
                let next = self.expected.entry(packet.flow).or_insert(0);
                match seq.cmp(next) {
                    Ordering::Less => self.duplicates += 1,
                    Ordering::Equal => {
                        *next += 1;
                        while self.early.remove(&(packet.flow, *next)) {
                            *next += 1;
                        }
                    }
                    Ordering::Greater => {
                        self.early.insert((packet.flow, seq));
                    }
                }
                let next = *next;
                ctx.send(packet.from, packet.flow, 40, Body::Ack { next });
            }
            Body::Ping(t) => ctx.send(packet.from, packet.flow, packet.size, Body::Pong(t)),
            Body::Ack { .. } | Body::Pong(_) => {}
        }
    }

    fn report(&self) -> String {
        let mut flows: Vec<_> = self.expected.iter().collect();
        flows.sort();
        let flows: Vec<String> = flows.into_iter().map(|(f, n)| format!("{f}:{n}")).collect();
        format!("received [{}] duplicates {} early {}", flows.join(" "), self.duplicates, self.early.len())
    }
}

struct Pinger {
    to: NodeId,
    left: u32,
    samples: Vec<Time>,
    log: Rc<RefCell<Vec<String>>>,
}

impl Agent for Pinger {
    fn start(&mut self, ctx: &mut Context) {
        self.timeout(0, ctx);
    }

    fn receive(&mut self, packet: &Packet, ctx: &mut Context) {
        if let Body::Pong(sent) = packet.body {
            let rtt = ctx.now - sent;
            self.log.borrow_mut().push(format!("{} rtt {rtt}", ctx.me));
            self.samples.push(rtt);
        }
    }

    fn timeout(&mut self, _: u64, ctx: &mut Context) {
        if self.left == 0 {
            return;
        }
        self.left -= 1;
        let now = ctx.now;
        ctx.send(self.to, 0, 64, Body::Ping(now));
        let jitter = Time(ctx.rng.below(3000));
        ctx.timer(Time::from_millis(20) + jitter, 0);
    }

    fn report(&self) -> String {
        let n = self.samples.len() as u64;
        let sum: u64 = self.samples.iter().map(|t| t.0).sum();
        match sum.checked_div(n) {
            Some(mean) => {
                let spread = self.samples.iter().max().zip(self.samples.iter().min()).map(|(a, b)| *a - *b);
                format!("{n} answers, mean {}, spread {}", Time(mean), spread.unwrap_or(Time::ZERO))
            }
            None => "no answers".to_string(),
        }
    }
}

// ---------------------------------------------------------------- network --

#[derive(Debug, PartialEq)]
enum NetError {
    UnknownNode(String),
    NoRoute { from: NodeId, to: NodeId },
    BadLine { line: usize, reason: String },
    TimeUp(Time),
}

impl Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NetError::UnknownNode(n) => write!(f, "unknown node {n}"),
            NetError::NoRoute { from, to } => write!(f, "no route from {from} to {to}"),
            NetError::BadLine { line, reason } => write!(f, "line {line}: {reason}"),
            NetError::TimeUp(t) => write!(f, "not finished at {t}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Counters {
    sent: u64,
    delivered: u64,
    lost: u64,
    dropped: u64,
    expired: u64,
    events: u64,
    latency: Histogram<8>,
}

#[derive(Debug, Clone, PartialEq)]
struct Histogram<const N: usize> {
    buckets: [u32; N],
    width: u64,
}

impl<const N: usize> Default for Histogram<N> {
    fn default() -> Self {
        Histogram { buckets: [0; N], width: 10_000 }
    }
}

impl Default for Counters {
    fn default() -> Self {
        Counters { sent: 0, delivered: 0, lost: 0, dropped: 0, expired: 0, events: 0, latency: Histogram::default() }
    }
}

impl<const N: usize> Histogram<N> {
    fn add(&mut self, t: Time) {
        let i = ((t.0 / self.width) as usize).min(N - 1);
        self.buckets[i] += 1;
    }

    fn draw(&self) -> String {
        let top = self.buckets.iter().copied().max().unwrap_or(0).max(1);
        let mut out = String::new();
        for (i, n) in self.buckets.iter().enumerate() {
            let bar = "#".repeat((n * 30).div_ceil(top) as usize);
            let from = i as u64 * self.width / 1000;
            out.push_str(&format!("  {from:>3}ms{} {n:>5} {bar}\n", if i + 1 == N { "+" } else { " " }));
        }
        out
    }
}

struct Network {
    names: Vec<String>,
    agents: Vec<Option<Box<dyn Agent>>>,
    links: Vec<Link>,
    /// next link for (at, destination)
    routes: HashMap<(NodeId, NodeId), usize>,
    events: BinaryHeap<Event>,
    now: Time,
    order: u64,
    packets: u64,
    born: HashMap<u64, Time>,
    rng: Rng,
    counters: Counters,
    open_flows: HashSet<u16>,
    finished: Vec<(u16, Time)>,
}

impl Network {
    fn new(seed: u64) -> Self {
        Network {
            names: Vec::new(),
            agents: Vec::new(),
            links: Vec::new(),
            routes: HashMap::new(),
            events: BinaryHeap::new(),
            now: Time::ZERO,
            order: 0,
            packets: 0,
            born: HashMap::new(),
            rng: Rng(seed),
            counters: Counters::default(),
            open_flows: HashSet::new(),
            finished: vec![],
        }
    }

    /// `a - b latency=3 rate=500 loss=0.1 queue=4`, one link per line.
    fn parse(text: &str, seed: u64) -> Result<Network, NetError> {
        let mut net = Network::new(seed);
        for (i, line) in text.lines().enumerate() {
            let fail = |reason: &str| NetError::BadLine { line: i + 1, reason: reason.to_string() };
            let mut words = line.split_whitespace();
            let Some(a) = words.next() else { continue };
            if words.next() != Some("-") {
                return Err(fail("expected '-'"));
            }
            let b = words.next().ok_or_else(|| fail("a link has two ends"))?;
            let mut spec = LinkSpec::default();
            for option in words {
                let (key, value) = option.split_once('=').ok_or_else(|| fail("options are key=value"))?;
                let bad = |e: &dyn Display| fail(&format!("{key}: {e}"));
                match key {
                    "latency" => spec.latency = Time::from_millis(value.parse::<u64>().map_err(|e| bad(&e))?),
                    "rate" => spec.bytes_per_ms = value.parse::<u32>().map_err(|e| bad(&e))?,
                    "queue" => spec.queue = value.parse::<usize>().map_err(|e| bad(&e))?,
                    "loss" => match value.parse::<f64>() {
                        Ok(p) if (0.0..1.0).contains(&p) => spec.loss = p,
                        Ok(p) => return Err(bad(&format!("{p} is not a probability"))),
                        Err(e) => return Err(bad(&e)),
                    },
                    other => return Err(fail(&format!("unknown option {other}"))),
                }
            }
            let (a, b) = (net.node(a), net.node(b));
            net.connect(a, b, spec);
        }
        net.find_routes();
        Ok(net)
    }

    fn node(&mut self, name: &str) -> NodeId {
        match self.lookup(name) {
            Ok(id) => id,
            Err(_) => {
                self.names.push(name.to_string());
                self.agents.push(None);
                NodeId(self.names.len() as u32 - 1)
            }
        }
    }

    fn lookup(&self, name: &str) -> Result<NodeId, NetError> {
        self.names
            .iter()
            .position(|n| n == name)
            .map(|i| NodeId(i as u32))
            .ok_or_else(|| NetError::UnknownNode(name.to_string()))
    }

    fn connect(&mut self, a: NodeId, b: NodeId, spec: LinkSpec) {
        for (from, to) in [(a, b), (b, a)] {
            self.links.push(Link { from, to, spec, waiting: VecDeque::new(), busy: false, carried: 0 });
        }
    }

    /// Dijkstra from every node; remembers the first link of each shortest path.
    fn find_routes(&mut self) {
        #[derive(PartialEq, Eq, PartialOrd, Ord)]
        struct Visit(std::cmp::Reverse<u64>, std::cmp::Reverse<u32>, Option<usize>);

        let mut outgoing: BTreeMap<NodeId, Vec<usize>> = BTreeMap::new();
        for (i, l) in self.links.iter().enumerate() {
            outgoing.entry(l.from).or_default().push(i);
        }
        self.routes.clear();
        for source in (0..self.names.len() as u32).map(NodeId) {
            let mut done = HashSet::new();
            let mut heap = BinaryHeap::from([Visit(std::cmp::Reverse(0), std::cmp::Reverse(source.0), None)]);
            while let Some(Visit(std::cmp::Reverse(cost), std::cmp::Reverse(at), first)) = heap.pop() {
                let at = NodeId(at);
                if !done.insert(at) {
                    continue;
                }
                if let Some(link) = first {
                    self.routes.insert((source, at), link);
                }
                for &i in outgoing.get(&at).map(Vec::as_slice).unwrap_or(&[]) {
                    let l = &self.links[i];
                    let cost = cost + l.spec.latency.0 + 1_000_000 / u64::from(l.spec.bytes_per_ms.max(1));
                    heap.push(Visit(std::cmp::Reverse(cost), std::cmp::Reverse(l.to.0), first.or(Some(i))));
                }
            }
        }
    }

    fn install<A: Agent + 'static>(&mut self, name: &str, agent: A) -> Result<NodeId, NetError> {
        let id = self.lookup(name)?;
        self.agents[id.0 as usize] = Some(Box::new(agent));
        Ok(id)
    }

    fn schedule(&mut self, at: Time, kind: EventKind) {
        self.order += 1;
        self.events.push(Event { at, order: self.order, kind });
    }

    fn with_agent(&mut self, node: NodeId, f: impl FnOnce(&mut dyn Agent, &mut Context)) -> Result<(), NetError> {
        // The agent leaves its place, so that it cannot reach itself through the network.
        let Some(mut agent) = self.agents[node.0 as usize].take() else { return Ok(()) };
        let mut ctx = Context { now: self.now, me: node, rng: &mut self.rng, actions: Vec::new() };
        f(agent.as_mut(), &mut ctx);
        let actions = ctx.actions;
        self.agents[node.0 as usize] = Some(agent);
        for action in actions {
            match action {
                Action::Send { to, flow, size, body } => {
                    self.packets += 1;
                    self.counters.sent += 1;
                    self.born.insert(self.packets, self.now);
                    let packet = Packet { id: self.packets, from: node, to, flow, size, ttl: 8, body };
                    self.forward(node, packet)?;
                }
                Action::Timer { after, token } => {
                    self.schedule(self.now + after, EventKind::Timer { node, token });
                }
                Action::Finished(flow) => {
                    self.open_flows.remove(&flow);
                    self.finished.push((flow, self.now));
                }
            }
        }
        Ok(())
    }

    fn forward(&mut self, at: NodeId, packet: Packet) -> Result<(), NetError> {
        let link = *self.routes.get(&(at, packet.to)).ok_or(NetError::NoRoute { from: at, to: packet.to })?;
        let l = &mut self.links[link];
        if l.busy {
            if l.waiting.len() < l.spec.queue {
                l.waiting.push_back(packet);
            } else {
                self.counters.dropped += 1;
                self.born.remove(&packet.id);
            }
            return Ok(());
        }
        self.transmit(link, packet);
        Ok(())
    }

    fn transmit(&mut self, link: usize, packet: Packet) {
        let l = &mut self.links[link];
        l.busy = true;
        l.carried += u64::from(packet.size);
        let sending = Time(u64::from(packet.size) * 1000 / u64::from(l.spec.bytes_per_ms));
        let (arrival, node) = (self.now + sending + l.spec.latency, l.to);
        let lost = self.rng.chance(l.spec.loss);
        self.schedule(self.now + sending, EventKind::LinkFree { link });
        if lost {
            self.counters.lost += 1;
            self.born.remove(&packet.id);
        } else {
            self.schedule(arrival, EventKind::Arrive { node, packet });
        }
    }

    fn handle(&mut self, kind: EventKind) -> Result<(), NetError> {
        match kind {
            EventKind::Arrive { node, packet } if packet.to == node => {
                self.counters.delivered += 1;
                if let Some(age) = self.born.remove(&packet.id).and_then(|t| self.now.since(t)) {
                    self.counters.latency.add(age);
                }
                self.with_agent(node, |a, ctx| a.receive(&packet, ctx))
            }
            EventKind::Arrive { packet: Packet { ttl: 0, id, .. }, .. } => {
                self.counters.expired += 1;
                self.born.remove(&id);
                Ok(())
            }
            EventKind::Arrive { node, mut packet } => {
                packet.ttl -= 1;
                self.forward(node, packet)
            }
            EventKind::LinkFree { link } => {
                self.links[link].busy = false;
                if let Some(p) = self.links[link].waiting.pop_front() {
                    self.transmit(link, p);
                }
                Ok(())
            }
            EventKind::Timer { node, token } => self.with_agent(node, |a, ctx| a.timeout(token, ctx)),
        }
    }

    fn run(&mut self, flows: impl IntoIterator<Item = u16>, limit: Time) -> Result<Time, NetError> {
        self.open_flows.extend(flows);
        for i in 0..self.agents.len() {
            self.with_agent(NodeId(i as u32), |a, ctx| a.start(ctx))?;
        }
        while let Some(Event { at, kind, .. }) = self.events.pop() {
            if at > limit {
                return Err(NetError::TimeUp(limit));
            }
            self.now = at;
            self.counters.events += 1;
            self.handle(kind)?;
            if self.open_flows.is_empty() && !self.finished.is_empty() {
                break;
            }
        }
        Ok(self.now)
    }

    fn summary(&self) -> String {
        let mut out = String::new();
        for (name, agent) in self.names.iter().zip(&self.agents) {
            if let Some(a) = agent {
                out += &format!("  {name}: {}\n", a.report());
            }
        }
        let c = &self.counters;
        out += &format!(
            "  {} sent, {} delivered, {} lost, {} dropped, {} expired, {} events\n",
            c.sent, c.delivered, c.lost, c.dropped, c.expired, c.events
        );
        for (flow, at) in &self.finished {
            out += &format!("  flow {flow} finished at {at}\n");
        }
        if let Some(l) = self.links.iter().max_by_key(|l| l.carried) {
            let name = |n: NodeId| self.names[n.0 as usize].as_str();
            out += &format!("  busiest link {}->{} with {} bytes\n", name(l.from), name(l.to), l.carried);
        }
        out
    }
}

const TOPOLOGY: &str = "\
a - s1 latency=1 rate=2000
b - s1 latency=1 rate=2000
s1 - s2 latency=10 rate=400 loss=0.02 queue=6
s2 - c latency=1
s2 - d latency=2 rate=100
s1 - s3 latency=3
s3 - s2 latency=20
";

fn scenario(window: u32, adaptive: bool, packets: u32, seed: u64) -> Result<Network, NetError> {
    let mut net = Network::parse(TOPOLOGY, seed)?;
    let c = net.install("c", Receiver::default())?;
    let d = net.install("d", Receiver::default())?;
    let make = |to, flow| {
        let s = Sender::new(to, flow, packets, window);
        if adaptive { s.adaptive() } else { s }
    };
    net.install("a", make(c, 1))?;
    net.install("b", make(d, 2))?;
    net.run([1, 2], Time::from_millis(2_000_000))?;
    Ok(net)
}

fn main() {
    let scale: u32 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(40);
    for (name, window, adaptive) in [("stop and wait", 1, false), ("window 8", 8, false), ("adaptive", 4, true)] {
        println!("{name}");
        match scenario(window, adaptive, scale, 7) {
            Ok(net) => {
                print!("{}", net.summary());
                if adaptive {
                    print!("{}", net.counters.latency.draw());
                }
            }
            Err(e) => println!("  failed: {e}"),
        }
    }

    let log = Rc::new(RefCell::new(Vec::new()));
    let mut net = Network::parse("x - y latency=4 rate=64\ny - z latency=2 loss=0.25", 3).unwrap();
    let z = net.install("z", Receiver::default()).unwrap();
    net.install("x", Pinger { to: z, left: 6, samples: vec![], log: Rc::clone(&log) }).unwrap();
    let end = net.run([], Time::from_millis(500));
    println!("ping ended {}", end.map_or_else(|e| e.to_string(), |t| t.to_string()));
    print!("{}", net.summary());
    println!("{}", log.borrow().join("; "));

    for (text, agent) in [
        ("a b", "a"),
        ("a - ", "a"),
        ("a - b speed=3", "a"),
        ("a - b loss=1.5", "a"),
        ("a - b\n\nb - c rate=fast", "a"),
        ("a - b\nc - d", "z"),
        ("a - b\nc - d", "a"),
    ] {
        let result = Network::parse(text, 1).and_then(|mut n| {
            let far = NodeId(3);
            n.install(agent, Sender::new(far, 9, 1, 1))?;
            n.run([9], Time::from_millis(100))
        });
        match result {
            Ok(t) => println!("{text:?}: finished at {t}"),
            Err(e) => println!("{text:?}: {e}"),
        }
    }
}

#[test]
fn events_come_in_order() {
    let mut net = Network::new(1);
    for t in [30, 10, 20, 10] {
        net.schedule(Time(t), EventKind::LinkFree { link: t as usize });
    }
    let order: Vec<(u64, u64)> = std::iter::from_fn(|| net.events.pop()).map(|e| (e.at.0, e.order)).collect();
    assert_eq!(order, [(10, 2), (10, 4), (20, 3), (30, 1)]);
}

#[test]
fn everything_arrives() {
    for seed in 0..5 {
        let net = scenario(8, true, 30, seed).unwrap();
        assert_eq!(net.finished.len(), 2);
        assert!(net.agents[net.lookup("a").unwrap().0 as usize].as_ref().unwrap().report().starts_with("sent 30/30"));
    }
}

#[test]
fn same_seed_same_result() {
    let (a, b) = (scenario(4, false, 25, 11).unwrap(), scenario(4, false, 25, 11).unwrap());
    assert_eq!(a.counters, b.counters);
    assert_eq!(a.finished, b.finished);
}

#[test]
fn prefers_the_fast_path() {
    let net = Network::parse(TOPOLOGY, 0).unwrap();
    let (a, c) = (net.lookup("a").unwrap(), net.lookup("c").unwrap());
    let s1 = net.links[net.routes[&(a, c)]].to;
    assert_eq!(net.names[s1.0 as usize], "s1");
    assert_eq!(net.links[net.routes[&(s1, c)]].to, net.lookup("s2").unwrap());
}

#[test]
fn wide_window_is_faster() {
    let time = |w| scenario(w, false, 40, 5).unwrap().now;
    assert!(time(8) < time(1));
}

#[test]
fn missing_routes() {
    let mut net = Network::parse("a - b\nc - d", 0).unwrap();
    let d = net.lookup("d").unwrap();
    let a = net.install("a", Sender::new(d, 1, 1, 1)).unwrap();
    assert_eq!(net.run([1], Time(1000)), Err(NetError::NoRoute { from: a, to: d }));
}
