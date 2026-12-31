//! A connection whose state is part of its type (typestate), next to the same protocol as a
//! runtime state machine with a transition table. Both must agree.
use std::fmt;
use std::marker::PhantomData;

mod states {
    pub trait State {
        const NAME: &'static str;
    }
    #[derive(Debug)]
    pub struct Closed;
    #[derive(Debug)]
    pub struct Connecting;
    #[derive(Debug)]
    pub struct Open;
    #[derive(Debug)]
    pub struct Draining;

    impl State for Closed {
        const NAME: &'static str = "closed";
    }
    impl State for Connecting {
        const NAME: &'static str = "connecting";
    }
    impl State for Open {
        const NAME: &'static str = "open";
    }
    impl State for Draining {
        const NAME: &'static str = "draining";
    }

    /// States in which data may still be received.
    pub trait CanReceive: State {}
    impl CanReceive for Open {}
    impl CanReceive for Draining {}
}

use states::{CanReceive, Closed, Connecting, Draining, Open, State};

#[derive(Debug, Default, Clone, PartialEq)]
struct Stats {
    sent: usize,
    received: usize,
    attempts: u32,
    history: Vec<&'static str>,
}

struct Connection<S: State> {
    peer: String,
    stats: Stats,
    outbox: Vec<String>,
    _state: PhantomData<S>,
}

impl<S: State> Connection<S> {
    fn transition<T: State>(mut self) -> Connection<T> {
        self.stats.history.push(T::NAME);
        Connection { peer: self.peer, stats: self.stats, outbox: self.outbox, _state: PhantomData }
    }

    fn state(&self) -> &'static str {
        S::NAME
    }
}

impl<S: State> fmt::Display for Connection<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} [{}] sent={} received={}", self.peer, S::NAME, self.stats.sent, self.stats.received)
    }
}

impl Connection<Closed> {
    fn new(peer: impl Into<String>) -> Self {
        Connection { peer: peer.into(), stats: Stats::default(), outbox: Vec::new(), _state: PhantomData }
    }

    fn connect(mut self) -> Connection<Connecting> {
        self.stats.attempts += 1;
        self.transition()
    }
}

impl Connection<Connecting> {
    /// The handshake either succeeds or sends us back to `Closed`.
    fn handshake(self, answer: &str) -> Result<Connection<Open>, (Connection<Closed>, String)> {
        match answer.strip_prefix("HELLO ") {
            Some(version) if version.parse::<u32>().is_ok_and(|v| v >= 2) => Ok(self.transition()),
            Some(version) => Err((self.transition(), format!("version {version} is not supported"))),
            None => Err((self.transition(), format!("unexpected answer {answer:?}"))),
        }
    }
}

impl Connection<Open> {
    fn send(&mut self, message: &str) -> &mut Self {
        self.outbox.push(message.to_owned());
        self.stats.sent += message.len();
        self
    }

    fn start_closing(self) -> Connection<Draining> {
        self.transition()
    }
}

impl<S: CanReceive> Connection<S> {
    fn receive(&mut self, data: &[u8]) -> usize {
        self.stats.received += data.len();
        data.len()
    }
}

impl Connection<Draining> {
    fn finish(self) -> (Connection<Closed>, Vec<String>) {
        let mut closed: Connection<Closed> = self.transition();
        let unsent = std::mem::take(&mut closed.outbox);
        (closed, unsent)
    }
}

// The same protocol, checked at run time.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Phase {
    Closed,
    Connecting,
    Open,
    Draining,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    Connect,
    HandshakeOk,
    HandshakeFailed,
    Send,
    Receive,
    Close,
    Drained,
}

#[derive(Debug, PartialEq)]
struct Rejected {
    phase: Phase,
    event: Event,
}

impl fmt::Display for Rejected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} is not allowed while {:?}", self.event, self.phase)
    }
}

const TRANSITIONS: &[(Phase, Event, Phase)] = &[
    (Phase::Closed, Event::Connect, Phase::Connecting),
    (Phase::Connecting, Event::HandshakeOk, Phase::Open),
    (Phase::Connecting, Event::HandshakeFailed, Phase::Closed),
    (Phase::Open, Event::Send, Phase::Open),
    (Phase::Open, Event::Receive, Phase::Open),
    (Phase::Open, Event::Close, Phase::Draining),
    (Phase::Draining, Event::Receive, Phase::Draining),
    (Phase::Draining, Event::Drained, Phase::Closed),
];

struct Machine {
    phase: Phase,
    trace: Vec<Phase>,
    on_change: Vec<Box<dyn FnMut(Phase, Phase)>>,
}

impl Machine {
    fn new() -> Self {
        Machine { phase: Phase::Closed, trace: vec![Phase::Closed], on_change: Vec::new() }
    }

    fn feed(&mut self, event: Event) -> Result<Phase, Rejected> {
        let &(_, _, next) = TRANSITIONS
            .iter()
            .find(|(from, on, _)| *from == self.phase && *on == event)
            .ok_or(Rejected { phase: self.phase, event })?;
        if next != self.phase {
            for callback in &mut self.on_change {
                callback(self.phase, next);
            }
            self.trace.push(next);
        }
        self.phase = next;
        Ok(next)
    }

    fn run(&mut self, events: &[Event]) -> Result<usize, (usize, Rejected)> {
        for (i, &event) in events.iter().enumerate() {
            self.feed(event).map_err(|e| (i, e))?;
        }
        Ok(events.len())
    }
}

fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Closed => Closed::NAME,
        Phase::Connecting => Connecting::NAME,
        Phase::Open => Open::NAME,
        Phase::Draining => Draining::NAME,
    }
}

fn main() {
    let connection = Connection::new("db.internal:5432");
    println!("{connection}");
    let connecting = connection.connect();
    println!("{connecting}");
    let closed = match connecting.handshake("HELLO 1") {
        Ok(open) => panic!("version 1 must be refused, got {open}"),
        Err((closed, reason)) => {
            println!("handshake failed: {reason}; back to {}", closed.state());
            closed
        }
    };
    let closed = match closed.connect().handshake("HTTP/1.1 200 OK") {
        Ok(_) => unreachable!(),
        Err((closed, reason)) => {
            println!("handshake failed: {reason}");
            closed
        }
    };
    let mut open = closed.connect().handshake("HELLO 3").unwrap_or_else(|(_, reason)| panic!("{reason}"));
    open.send("BEGIN").send("INSERT 1").send("COMMIT");
    let got = open.receive(b"ok ok ok");
    println!("{open}; received {got} bytes just now");
    let mut draining = open.start_closing();
    draining.receive(b"late answer");
    // `draining.send("x")` would not compile: there is no `send` in this state.
    let (closed, unsent) = draining.finish();
    println!("{closed}; unsent: {unsent:?}; attempts: {}", closed.stats.attempts);
    println!("typestate history: {}", closed.stats.history.join(" > "));
    println!("size of a connection is the same in every state: {}", size_of::<Connection<Open>>() == size_of::<Connection<Closed>>());

    use Event::*;
    let mut machine = Machine::new();
    let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = log.clone();
    machine.on_change.push(Box::new(move |from, to| sink.borrow_mut().push(format!("{from:?}->{to:?}"))));
    let mut changes = 0;
    machine.on_change.push(Box::new(move |_, _| {
        changes += 1;
        if changes == 3 {
            println!("(third change seen by the second listener)");
        }
    }));
    let script = [Connect, HandshakeFailed, Connect, HandshakeFailed, Connect, HandshakeOk, Send, Send, Send, Receive, Close, Receive, Drained];
    println!("script of {} events: {:?}", script.len(), machine.run(&script));
    let runtime_history: Vec<&str> = machine.trace.iter().skip(1).map(|&p| phase_name(p)).collect();
    println!("runtime history:   {}", runtime_history.join(" > "));
    assert_eq!(runtime_history, closed.stats.history);
    println!("listener saw: {}", log.borrow().join(", "));

    for bad in [&[Send][..], &[Connect, Connect], &[Connect, HandshakeOk, Close, Send], &[Connect, HandshakeOk, Drained], &[]] {
        let mut machine = Machine::new();
        match machine.run(bad) {
            Ok(n) => println!("{bad:?}: all {n} accepted, now {:?}", machine.phase),
            Err((at, rejected)) => println!("{bad:?}: event {at} rejected: {rejected}"),
        }
    }
    let reachable: Vec<Phase> = [Phase::Closed, Phase::Connecting, Phase::Open, Phase::Draining]
        .into_iter()
        .filter(|p| TRANSITIONS.iter().any(|(_, _, to)| to == p))
        .collect();
    let dead_ends = TRANSITIONS.iter().filter(|(_, _, to)| !TRANSITIONS.iter().any(|(from, _, _)| from == to)).count();
    println!("{} of 4 phases can be entered, {dead_ends} dead ends", reachable.len());
}
