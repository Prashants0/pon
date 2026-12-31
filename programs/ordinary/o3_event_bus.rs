//! An event bus as a library: typed topics, boxed handlers, handlers that borrow from the
//! caller (lifetimes), filters, priorities, and unsubscribing while events are being delivered.
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Debug;
use std::rc::{Rc, Weak};

/// What a handler tells the bus after it saw an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Continue,
    /// No handler with a lower priority sees this event.
    Stop,
    /// Remove this handler.
    Unsubscribe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HandlerId(u32);

struct Handler<'a, E> {
    id: HandlerId,
    priority: i32,
    filter: Option<Box<dyn Fn(&E) -> bool + 'a>>,
    call: Box<dyn FnMut(&E) -> Flow + 'a>,
    seen: u32,
}

/// A bus for one type of event. Handlers may borrow data that lives for `'a`.
pub struct Topic<'a, E> {
    handlers: Vec<Handler<'a, E>>,
    next_id: u32,
    delivered: u64,
}

impl<'a, E> Default for Topic<'a, E> {
    fn default() -> Self {
        Topic { handlers: Vec::new(), next_id: 1, delivered: 0 }
    }
}

pub struct Subscription<'t, 'a, E> {
    topic: &'t mut Topic<'a, E>,
    priority: i32,
    filter: Option<Box<dyn Fn(&E) -> bool + 'a>>,
}

impl<'t, 'a, E> Subscription<'t, 'a, E> {
    pub fn priority(mut self, priority: i32) -> Self {
        self.priority = priority;
        self
    }

    pub fn only_if(mut self, filter: impl Fn(&E) -> bool + 'a) -> Self {
        self.filter = Some(Box::new(filter));
        self
    }

    pub fn call(self, handler: impl FnMut(&E) -> Flow + 'a) -> HandlerId {
        let id = HandlerId(self.topic.next_id);
        self.topic.next_id += 1;
        self.topic.handlers.push(Handler { id, priority: self.priority, filter: self.filter, call: Box::new(handler), seen: 0 });
        // Highest priority first; among equals the older handler first.
        self.topic.handlers.sort_by_key(|h| (std::cmp::Reverse(h.priority), h.id));
        id
    }

    /// For handlers that never stop or leave.
    pub fn watch(self, mut handler: impl FnMut(&E) + 'a) -> HandlerId {
        self.call(move |event| {
            handler(event);
            Flow::Continue
        })
    }
}

impl<'a, E> Topic<'a, E> {
    pub fn subscribe(&mut self) -> Subscription<'_, 'a, E> {
        Subscription { topic: self, priority: 0, filter: None }
    }

    pub fn unsubscribe(&mut self, id: HandlerId) -> bool {
        let before = self.handlers.len();
        self.handlers.retain(|h| h.id != id);
        self.handlers.len() != before
    }

    /// Returns how many handlers saw the event.
    pub fn publish(&mut self, event: &E) -> usize {
        let mut seen = 0;
        let mut leaving = Vec::new();
        for handler in self.handlers.iter_mut() {
            if handler.filter.as_ref().is_some_and(|accepts| !accepts(event)) {
                continue;
            }
            seen += 1;
            handler.seen += 1;
            match (handler.call)(event) {
                Flow::Continue => {}
                Flow::Stop => break,
                Flow::Unsubscribe => leaving.push(handler.id),
            }
        }
        self.handlers.retain(|h| !leaving.contains(&h.id));
        self.delivered += seen as u64;
        seen
    }

    pub fn publish_all<I>(&mut self, events: I) -> usize
    where
        I: IntoIterator,
        I::Item: std::borrow::Borrow<E>,
    {
        events.into_iter().map(|e| self.publish(std::borrow::Borrow::borrow(&e))).sum()
    }

    pub fn handler_count(&self) -> usize {
        self.handlers.len()
    }

    pub fn report(&self) -> Vec<(HandlerId, i32, u32)> {
        self.handlers.iter().map(|h| (h.id, h.priority, h.seen)).collect()
    }
}

/// Many topics in one place, found by the type of the event.
#[derive(Default)]
pub struct Bus {
    topics: HashMap<TypeId, Box<dyn Any>>,
}

impl Bus {
    pub fn topic<E: 'static>(&mut self) -> &mut Topic<'static, E> {
        self.topics
            .entry(TypeId::of::<E>())
            .or_insert_with(|| Box::new(Topic::<'static, E>::default()))
            .downcast_mut()
            .expect("the entry for a type holds a topic of that type")
    }

    pub fn emit<E: 'static + Debug>(&mut self, event: E) -> usize {
        self.topic::<E>().publish(&event)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Order {
    Placed { id: u32, total: f64 },
    Paid { id: u32 },
    Cancelled { id: u32, reason: String },
}

#[derive(Debug)]
struct Tick(u64);

struct Inventory {
    stock: RefCell<HashMap<&'static str, i32>>,
}

fn main() {
    // Handlers that borrow local data.
    let mut log: Vec<String> = Vec::new();
    let mut revenue = 0.0;
    let open_orders = RefCell::new(Vec::new());
    {
        let mut orders: Topic<Order> = Topic::default();
        orders.subscribe().priority(10).watch(|event| log.push(format!("{event:?}")));
        orders.subscribe().only_if(|e| matches!(e, Order::Placed { .. })).watch(|event| {
            if let Order::Placed { id, total } = event {
                revenue += total;
                open_orders.borrow_mut().push(*id);
            }
        });
        orders.subscribe().call(|event| match event {
            Order::Paid { id } | Order::Cancelled { id, .. } => {
                open_orders.borrow_mut().retain(|open| open != id);
                Flow::Continue
            }
            _ => Flow::Continue,
        });
        let fraud_check = orders.subscribe().priority(100).only_if(|e| matches!(e, Order::Placed { total, .. } if *total > 1000.0)).call(|event| {
            println!("held for review: {event:?}");
            Flow::Stop
        });
        let mut first_three = 0;
        orders.subscribe().priority(-5).call(move |_| {
            first_three += 1;
            if first_three == 3 { Flow::Unsubscribe } else { Flow::Continue }
        });

        let events = vec![
            Order::Placed { id: 1, total: 59.9 },
            Order::Placed { id: 2, total: 5000.0 },
            Order::Paid { id: 1 },
            Order::Placed { id: 3, total: 120.0 },
            Order::Cancelled { id: 3, reason: "changed my mind".to_string() },
            Order::Placed { id: 4, total: 10.1 },
        ];
        let seen = orders.publish_all(&events);
        println!("{} events were seen {seen} times by {} handlers (5 at the start)", events.len(), orders.handler_count());
        println!("per handler (id, priority, seen): {:?}", orders.report());
        println!("fraud check removed: {}, again: {}", orders.unsubscribe(fraud_check), orders.unsubscribe(fraud_check));
        println!("now a large order passes to {} handlers", orders.publish(&Order::Placed { id: 5, total: 2500.0 }));
        println!("delivered in total: {}", orders.delivered);
    }
    println!("log has {} lines, the last is {:?}", log.len(), log.last());
    println!("revenue {revenue:.2}, open orders {:?}", open_orders.into_inner());

    // Shared state through Rc, and a handler that disappears when its owner is dropped.
    let mut bus = Bus::default();
    let inventory = Rc::new(Inventory { stock: RefCell::new(HashMap::from([("bolt", 10), ("nut", 4)])) });
    let weak: Weak<Inventory> = Rc::downgrade(&inventory);
    bus.topic::<(&'static str, i32)>().subscribe().call(move |&(item, change)| match weak.upgrade() {
        Some(inventory) => {
            *inventory.stock.borrow_mut().entry(item).or_insert(0) += change;
            Flow::Continue
        }
        None => Flow::Unsubscribe,
    });
    let ticks = Rc::new(RefCell::new(Vec::new()));
    let ticks_seen = Rc::clone(&ticks);
    bus.topic::<Tick>().subscribe().only_if(|t: &Tick| t.0 % 2 == 0).watch(move |t| ticks_seen.borrow_mut().push(t.0));
    for n in 1..=6 {
        bus.emit(Tick(n));
    }
    println!("deliveries: {} {} {}", bus.emit(("bolt", -3)), bus.emit(("washer", 25)), bus.emit(("nut", -4)));
    let mut stock: Vec<(&str, i32)> = inventory.stock.borrow().iter().map(|(k, v)| (*k, *v)).collect();
    stock.sort();
    println!("stock {stock:?}; even ticks {:?}", ticks.borrow());
    println!("strong {} weak {}", Rc::strong_count(&inventory), Rc::weak_count(&inventory));
    drop(inventory);
    println!("after the inventory is gone: seen by {}, then by {}", bus.emit(("bolt", 1)), bus.emit(("bolt", 1)));
    println!("no handlers for this type: {}; topics: {}", bus.emit("just a string"), bus.topics.len());
    println!("a String event is another type: {}", bus.emit(String::from("owned")));
}
