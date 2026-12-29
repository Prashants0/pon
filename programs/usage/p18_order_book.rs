use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Buy,
    Sell,
}

#[derive(Debug, Clone)]
struct Order {
    id: u64,
    side: Side,
    price: u64,
    qty: u64,
}

#[derive(Debug)]
struct Trade {
    buy_id: u64,
    sell_id: u64,
    price: u64,
    qty: u64,
}

struct OrderBook {
    bids: BTreeMap<u64, VecDeque<Order>>,
    asks: BTreeMap<u64, VecDeque<Order>>,
    trades: Vec<Trade>,
}

impl OrderBook {
    fn new() -> Self {
        Self {
            bids: BTreeMap::new(),
            asks: BTreeMap::new(),
            trades: Vec::new(),
        }
    }

    fn submit(&mut self, mut order: Order) {
        match order.side {
            Side::Buy => {
                while order.qty > 0 {
                    let Some((&best_ask, _)) = self.asks.first_key_value() else {
                        break;
                    };
                    if best_ask > order.price {
                        break;
                    }
                    let queue = self.asks.get_mut(&best_ask).unwrap();
                    let resting = queue.front_mut().unwrap();
                    let fill = order.qty.min(resting.qty);
                    order.qty -= fill;
                    resting.qty -= fill;
                    self.trades.push(Trade {
                        buy_id: order.id,
                        sell_id: resting.id,
                        price: best_ask,
                        qty: fill,
                    });
                    if resting.qty == 0 {
                        queue.pop_front();
                    }
                    if queue.is_empty() {
                        self.asks.remove(&best_ask);
                    }
                }
                if order.qty > 0 {
                    self.bids.entry(order.price).or_default().push_back(order);
                }
            }
            Side::Sell => {
                while order.qty > 0 {
                    let Some((&best_bid, _)) = self.bids.last_key_value() else {
                        break;
                    };
                    if best_bid < order.price {
                        break;
                    }
                    let queue = self.bids.get_mut(&best_bid).unwrap();
                    let resting = queue.front_mut().unwrap();
                    let fill = order.qty.min(resting.qty);
                    order.qty -= fill;
                    resting.qty -= fill;
                    self.trades.push(Trade {
                        buy_id: resting.id,
                        sell_id: order.id,
                        price: best_bid,
                        qty: fill,
                    });
                    if resting.qty == 0 {
                        queue.pop_front();
                    }
                    if queue.is_empty() {
                        self.bids.remove(&best_bid);
                    }
                }
                if order.qty > 0 {
                    self.asks.entry(order.price).or_default().push_back(order);
                }
            }
        }
    }

    fn spread(&self) -> Option<(u64, u64)> {
        let (&b, _) = self.bids.last_key_value()?;
        let (&a, _) = self.asks.first_key_value()?;
        Some((b, a))
    }
}

fn main() {
    let mut book = OrderBook::new();
    let orders = [
        Order { id: 1, side: Side::Sell, price: 105, qty: 10 },
        Order { id: 2, side: Side::Sell, price: 102, qty: 5 },
        Order { id: 3, side: Side::Sell, price: 102, qty: 8 },
        Order { id: 4, side: Side::Buy, price: 100, qty: 12 },
        Order { id: 5, side: Side::Buy, price: 103, qty: 9 },
        Order { id: 6, side: Side::Sell, price: 99, qty: 10 },
        Order { id: 7, side: Side::Buy, price: 105, qty: 12 },
    ];
    for o in orders {
        book.submit(o);
    }
    for t in &book.trades {
        println!("TRADE buy={} sell={} px={} qty={}", t.buy_id, t.sell_id, t.price, t.qty);
    }
    println!("spread={:?}", book.spread());
    let bid_depth: u64 = book.bids.values().flatten().map(|o| o.qty).sum();
    let ask_depth: u64 = book.asks.values().flatten().map(|o| o.qty).sum();
    println!("resting depth bids={bid_depth} asks={ask_depth}");
}
