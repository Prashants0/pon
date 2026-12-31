// State machines behind one trait with associated types: a vending machine and a door lock run by the same driver.
use std::fmt::{self, Debug, Display};

trait Machine {
    type State: Copy + Debug + PartialEq;
    type Event: Debug;
    type Output: Display;
    type Error: Display;

    fn start(&self) -> Self::State;
    fn step(&mut self, state: Self::State, event: &Self::Event) -> Result<(Self::State, Option<Self::Output>), Self::Error>;
    fn is_final(&self, _state: Self::State) -> bool {
        false
    }
}

struct Trace<M: Machine> {
    steps: Vec<(M::State, M::State)>,
    outputs: Vec<M::Output>,
    errors: usize,
}

fn drive<M, I>(machine: &mut M, events: I) -> (M::State, Trace<M>)
where
    M: Machine,
    I: IntoIterator<Item = M::Event>,
{
    let mut state = machine.start();
    let mut trace = Trace { steps: Vec::new(), outputs: Vec::new(), errors: 0 };
    for event in events {
        if machine.is_final(state) {
            println!("  {event:?}: ignored, the machine has stopped");
            continue;
        }
        match machine.step(state, &event) {
            Ok((next, output)) => {
                match &output {
                    Some(out) => println!("  {event:?}: {state:?} -> {next:?}, gives {out}"),
                    None => println!("  {event:?}: {state:?} -> {next:?}"),
                }
                trace.steps.push((state, next));
                trace.outputs.extend(output);
                state = next;
            }
            Err(e) => {
                println!("  {event:?}: refused in {state:?}: {e}");
                trace.errors += 1;
            }
        }
    }
    (state, trace)
}

// ---------------------------------------------------------------- vending

#[derive(Debug, Clone, Copy, PartialEq)]
enum Vend {
    Idle,
    Paying { paid: u32 },
    OutOfOrder,
}

#[derive(Debug)]
enum VendEvent {
    Coin(u32),
    Select(&'static str),
    Cancel,
    Kick,
}

enum VendOutput {
    Item { name: &'static str, change: u32 },
    Refund(u32),
}

impl Display for VendOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VendOutput::Item { name, change: 0 } => write!(f, "a {name}"),
            VendOutput::Item { name, change } => write!(f, "a {name} and {change} back"),
            VendOutput::Refund(n) => write!(f, "{n} back"),
        }
    }
}

#[derive(Debug)]
enum VendError {
    BadCoin(u32),
    Unknown(&'static str),
    SoldOut(&'static str),
    NeedMore { price: u32, paid: u32 },
    NothingPaid,
}

impl Display for VendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VendError::BadCoin(c) => write!(f, "a coin of {c} is not taken"),
            VendError::Unknown(n) => write!(f, "there is no {n}"),
            VendError::SoldOut(n) => write!(f, "{n} is sold out"),
            VendError::NeedMore { price, paid } => write!(f, "{} more needed", price - paid),
            VendError::NothingPaid => f.write_str("nothing was paid"),
        }
    }
}

struct Vending {
    shelf: Vec<(&'static str, u32, u32)>,
    takings: u32,
}

impl Machine for Vending {
    type State = Vend;
    type Event = VendEvent;
    type Output = VendOutput;
    type Error = VendError;

    fn start(&self) -> Vend {
        Vend::Idle
    }

    fn step(&mut self, state: Vend, event: &VendEvent) -> Result<(Vend, Option<VendOutput>), VendError> {
        let paid = match state {
            Vend::Paying { paid } => paid,
            _ => 0,
        };
        match event {
            VendEvent::Kick => Ok((Vend::OutOfOrder, (paid > 0).then_some(VendOutput::Refund(paid)))),
            VendEvent::Coin(c) if [10, 20, 50, 100, 200].contains(c) => Ok((Vend::Paying { paid: paid + c }, None)),
            VendEvent::Coin(c) => Err(VendError::BadCoin(*c)),
            VendEvent::Cancel if paid == 0 => Err(VendError::NothingPaid),
            VendEvent::Cancel => Ok((Vend::Idle, Some(VendOutput::Refund(paid)))),
            VendEvent::Select(name) => {
                let slot = self.shelf.iter_mut().find(|s| s.0 == *name).ok_or(VendError::Unknown(name))?;
                let (_, price, left) = slot;
                if *left == 0 {
                    return Err(VendError::SoldOut(name));
                }
                if paid < *price {
                    return Err(VendError::NeedMore { price: *price, paid });
                }
                *left -= 1;
                self.takings += *price;
                Ok((Vend::Idle, Some(VendOutput::Item { name, change: paid - *price })))
            }
        }
    }

    fn is_final(&self, state: Vend) -> bool {
        state == Vend::OutOfOrder
    }
}

// ---------------------------------------------------------------- lock

#[derive(Debug, Clone, Copy, PartialEq)]
enum Lock {
    Locked { wrong: u8 },
    Open,
    Blocked,
}

struct Door {
    code: [u8; 4],
    entered: Vec<u8>,
}

impl Machine for Door {
    type State = Lock;
    type Event = char;
    type Output = String;
    type Error = &'static str;

    fn start(&self) -> Lock {
        Lock::Locked { wrong: 0 }
    }

    fn step(&mut self, state: Lock, key: &char) -> Result<(Lock, Option<String>), &'static str> {
        match (state, key) {
            (Lock::Open, 'L') => Ok((Lock::Locked { wrong: 0 }, Some("click".to_string()))),
            (Lock::Open, _) => Err("the door is open; press L to lock it"),
            (Lock::Locked { .. }, 'C') => {
                self.entered.clear();
                Ok((state, None))
            }
            (Lock::Locked { wrong }, c @ '0'..='9') => {
                self.entered.push(*c as u8 - b'0');
                if self.entered.len() < self.code.len() {
                    return Ok((state, None));
                }
                let right = self.entered == self.code;
                self.entered.clear();
                match (right, wrong) {
                    (true, _) => Ok((Lock::Open, Some("buzz".to_string()))),
                    (false, 2) => Ok((Lock::Blocked, Some("alarm".to_string()))),
                    (false, n) => Ok((Lock::Locked { wrong: n + 1 }, Some(format!("wrong code, {} left", 2 - n)))),
                }
            }
            (Lock::Locked { .. }, _) => Err("only digits and C"),
            (Lock::Blocked, _) => Err("blocked"),
        }
    }

    fn is_final(&self, state: Lock) -> bool {
        state == Lock::Blocked
    }
}

fn summary<M: Machine>(name: &str, end: M::State, trace: &Trace<M>) {
    let moved = trace.steps.iter().filter(|(a, b)| a != b).count();
    let outputs: Vec<String> = trace.outputs.iter().map(|o| o.to_string()).collect();
    println!("{name}: ends in {end:?}; {} steps, {moved} changed the state, {} refused; outputs: [{}]", trace.steps.len(), trace.errors, outputs.join("; "));
}

fn main() {
    use VendEvent::*;
    let mut vending = Vending { shelf: vec![("cola", 150, 2), ("water", 80, 1), ("nuts", 120, 0)], takings: 0 };
    println!("vending:");
    let events = vec![Select("cola"), Coin(100), Coin(25), Select("cola"), Coin(100), Select("cola"), Cancel, Coin(50), Coin(50), Select("tea"), Select("nuts"), Select("water"), Coin(200), Select("water"), Cancel, Coin(20), Kick, Coin(10), Select("cola")];
    let (end, trace) = drive(&mut vending, events);
    summary("vending", end, &trace);
    println!("takings {}, shelf {:?}", vending.takings, vending.shelf);

    println!("door:");
    let mut door = Door { code: [4, 7, 1, 1], entered: Vec::new() };
    let (end, trace) = drive(&mut door, "12C4711x9L00001111222233334711".chars());
    summary("door", end, &trace);
    let mut door = Door { code: [0, 0, 0, 0], entered: vec![] };
    let (end, trace) = drive(&mut door, "0000".chars().chain(std::iter::once('L')));
    summary::<Door>("second door", end, &trace);
}
