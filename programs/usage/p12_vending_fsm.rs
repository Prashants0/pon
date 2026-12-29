use std::collections::BTreeMap;

#[derive(Debug, Clone)]
struct Item {
    name: String,
    price_cents: u32,
    stock: u32,
}

#[derive(Debug, PartialEq, Eq)]
enum VendState {
    Idle,
    Accepting { inserted: u32 },
}

#[derive(Debug)]
enum VendError {
    UnknownCode(String),
    OutOfStock(String),
    InsufficientFunds { needed: u32, have: u32 },
    CannotMakeChange(u32),
}

struct VendingMachine {
    state: VendState,
    items: BTreeMap<String, Item>,
    coins: BTreeMap<u32, u32>, // denom -> count
    revenue: u32,
    log: Vec<String>,
}

impl VendingMachine {
    fn new() -> Self {
        let mut items = BTreeMap::new();
        items.insert("A1".into(), Item { name: "Water".into(), price_cents: 125, stock: 3 });
        items.insert("A2".into(), Item { name: "Cola".into(), price_cents: 175, stock: 2 });
        items.insert("B1".into(), Item { name: "Chips".into(), price_cents: 150, stock: 1 });

        let mut coins = BTreeMap::new();
        for (denom, count) in [(100, 2), (25, 4), (10, 5), (5, 5)] {
            coins.insert(denom, count);
        }

        Self {
            state: VendState::Idle,
            items,
            coins,
            revenue: 0,
            log: Vec::new(),
        }
    }

    fn insert_coin(&mut self, cents: u32) {
        *self.coins.entry(cents).or_insert(0) += 1;
        let next = match self.state {
            VendState::Idle => cents,
            VendState::Accepting { inserted } => inserted + cents,
        };
        self.state = VendState::Accepting { inserted: next };
        self.log.push(format!("insert {cents}c (balance {next}c)"));
    }

    fn compute_change(&self, mut amount: u32) -> Option<Vec<(u32, u32)>> {
        let mut plan = Vec::new();
        for (&denom, &avail) in self.coins.iter().rev() {
            if amount == 0 {
                break;
            }
            let take = (amount / denom).min(avail);
            if take > 0 {
                plan.push((denom, take));
                amount -= take * denom;
            }
        }
        if amount == 0 { Some(plan) } else { None }
    }

    fn select(&mut self, code: &str) -> Result<(String, Vec<(u32, u32)>), VendError> {
        let inserted = match self.state {
            VendState::Idle => 0,
            VendState::Accepting { inserted } => inserted,
        };
        let item = self
            .items
            .get(code)
            .ok_or_else(|| VendError::UnknownCode(code.to_string()))?;
        if item.stock == 0 {
            return Err(VendError::OutOfStock(item.name.clone()));
        }
        if inserted < item.price_cents {
            return Err(VendError::InsufficientFunds {
                needed: item.price_cents,
                have: inserted,
            });
        }
        let change_due = inserted - item.price_cents;
        let plan = self
            .compute_change(change_due)
            .ok_or(VendError::CannotMakeChange(change_due))?;

        for &(denom, count) in &plan {
            *self.coins.get_mut(&denom).unwrap() -= count;
        }
        let item_mut = self.items.get_mut(code).unwrap();
        item_mut.stock -= 1;
        let name = item_mut.name.clone();
        self.revenue += item_mut.price_cents;
        self.state = VendState::Idle;
        self.log.push(format!("vend {name}, change={change_due}c"));
        Ok((name, plan))
    }

    fn cancel(&mut self) -> u32 {
        let refunded = match self.state {
            VendState::Idle => 0,
            VendState::Accepting { inserted } => inserted,
        };
        self.state = VendState::Idle;
        self.log.push(format!("cancel refund {refunded}c"));
        refunded
    }
}

fn main() {
    let mut vm = VendingMachine::new();
    vm.insert_coin(100);
    vm.insert_coin(100);
    println!("buy A1: {:?}", vm.select("A1"));
    vm.insert_coin(100);
    println!("buy B1 short: {:?}", vm.select("B1"));
    vm.insert_coin(50);
    println!("buy B1 ok: {:?}", vm.select("B1"));
    vm.insert_coin(200);
    println!("buy B1 oos: {:?}", vm.select("B1"));
    println!("cancel: {}c", vm.cancel());
    println!("revenue: {}c", vm.revenue);
    for entry in &vm.log {
        println!("  log: {entry}");
    }
}
