//! State machines: a vending machine as an enum with data, and a traffic light by table.
use std::fmt;
use std::mem;

#[derive(Debug, Clone, PartialEq)]
enum State { Idle, HasMoney { cents: u32 }, Dispensing { item: Item, change: u32 }, OutOfOrder(String) }

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Item { Water, Cola, Chips }
impl Item { const fn price(self) -> u32 { match self { Item::Water => 100, Item::Cola => 180, Item::Chips => 220 } } }
impl TryFrom<char> for Item { type Error = String; fn try_from(c: char) -> Result<Self, String> { Ok(match c { 'w' => Item::Water, 'c' => Item::Cola, 'h' => Item::Chips, _ => return Err(format!("no item {c:?}")) }) } }

#[derive(Debug, Clone)]
enum Event { Coin(u32), Select(char), Take, Cancel, Kick, Repair }

#[derive(Debug)]
enum Reply { Nothing, Money(u32), Goods(Item, u32), Refused(&'static str) }

struct Machine { state: State, stock: [(Item, u8); 3], income: u32, history: Vec<(State, State)> }

impl Machine {
    fn new() -> Self { Machine { state: State::Idle, stock: [(Item::Water, 2), (Item::Cola, 1), (Item::Chips, 0)], income: 0, history: vec![] } }
    fn stock_of(&mut self, item: Item) -> &mut u8 { &mut self.stock.iter_mut().find(|(i, _)| *i == item).expect("all items are listed").1 }
    fn on(&mut self, event: Event) -> Reply {
        let before = self.state.clone();
        let (next, reply) = match (mem::replace(&mut self.state, State::Idle), event) {
            (State::Idle, Event::Coin(cents @ (10 | 20 | 50 | 100 | 200))) => (State::HasMoney { cents }, Reply::Nothing),
            (State::HasMoney { cents }, Event::Coin(more @ (10 | 20 | 50 | 100 | 200))) => (State::HasMoney { cents: cents + more }, Reply::Nothing),
            (s @ (State::Idle | State::HasMoney { .. }), Event::Coin(c)) => (s, Reply::Money(c)),
            (State::HasMoney { cents }, Event::Select(c)) => match Item::try_from(c) {
                Err(why) if c.is_ascii_punctuation() => (State::OutOfOrder(why), Reply::Money(cents)),
                Err(_) => (State::HasMoney { cents }, Reply::Refused("unknown item")),
                Ok(item) if *self.stock_of(item) == 0 => (State::HasMoney { cents }, Reply::Refused("sold out")),
                Ok(item) => match cents.checked_sub(item.price()) {
                    None => (State::HasMoney { cents }, Reply::Refused("not enough money")),
                    Some(change) => { *self.stock_of(item) -= 1; self.income += item.price(); (State::Dispensing { item, change }, Reply::Nothing) }
                },
            },
            (State::HasMoney { cents }, Event::Cancel) => (State::Idle, Reply::Money(cents)),
            (State::Dispensing { item, change }, Event::Take) => (State::Idle, Reply::Goods(item, change)),
            (State::OutOfOrder(_), Event::Repair) => (State::Idle, Reply::Nothing),
            (_, Event::Kick) => (State::OutOfOrder("kicked".into()), Reply::Nothing),
            (s, _) => (s, Reply::Refused("not now")),
        };
        if next != before { self.history.push((before, next.clone())); }
        self.state = next;
        reply
    }
}
impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            State::Idle => "idle".to_string(),
            State::HasMoney { cents } => format!("{}.{:02}", cents / 100, cents % 100),
            State::Dispensing { item, .. } => format!("giving {item:?}"),
            State::OutOfOrder(why) => format!("broken: {why}"),
        };
        f.pad(&text)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
enum Light { Red, RedYellow, Green, Yellow }
static NEXT: [(Light, u32); 4] = [(Light::RedYellow, 30), (Light::Green, 2), (Light::Yellow, 25), (Light::Red, 3)];
struct Clock { light: Light, left: u32 }
impl Clock {
    fn tick(&mut self) -> bool {
        self.left -= 1;
        if self.left > 0 { return false }
        let (next, _) = NEXT[self.light as usize];
        self.light = next;
        self.left = NEXT[next as usize].1;
        true
    }
}

fn main() {
    let mut m = Machine::new();
    use Event::*;
    let events = [Coin(50), Select('w'), Coin(30), Coin(200), Select('h'), Select('x'), Select('c'), Coin(10), Take, Take, Coin(200), Select('c'), Select('w'), Take, Coin(20), Cancel, Coin(100), Select('!'), Coin(10), Repair, Kick, Repair];
    for e in events {
        let text = format!("{e:?}");
        let reply = m.on(e);
        println!("{text:<12} {:<18} {}", m.state, match reply { Reply::Nothing => String::new(), Reply::Money(c) => format!("<- {c}"), Reply::Goods(i, c) => format!("<- {i:?} and {c}"), Reply::Refused(w) => format!("({w})") });
    }
    println!("income {}, stock {:?}, {} changes", m.income, m.stock, m.history.len());
    println!("{:?}", m.history.iter().filter(|(a, b)| mem::discriminant(a) == mem::discriminant(b)).count());
    let mut c = Clock { light: Light::Red, left: NEXT[Light::Red as usize].1 };
    let changes: Vec<(u32, Light)> = (1..=130).filter_map(|t| c.tick().then(|| (t, c.light))).collect();
    println!("{changes:?}");
}
