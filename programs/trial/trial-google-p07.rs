struct Item {
    code: &'static str,
    name: &'static str,
    price: u32,
    stock: u32,
}

#[derive(Debug, Clone, Copy)]
enum State {
    Idle,
    Accepting { credit: u32 },
    Dispensing { item_idx: usize, change: u32 },
}

enum Command {
    InsertCoin(u32),
    Select(&'static str),
    TakeItem,
    Cancel,
    Restock(&'static str, u32),
}

struct VendingMachine {
    state: State,
    items: Vec<Item>,
    revenue: u32,
}

impl VendingMachine {
    fn new() -> Self {
        Self {
            state: State::Idle,
            items: vec![
                Item { code: "A1", name: "Sparkling Water", price: 125, stock: 2 },
                Item { code: "B2", name: "Trail Mix", price: 175, stock: 1 },
                Item { code: "C3", name: "Cold Brew", price: 250, stock: 1 },
            ],
            revenue: 0,
        }
    }

    fn find_item(&self, code: &str) -> Option<usize> {
        self.items.iter().position(|item| item.code == code)
    }

    fn step(&mut self, cmd: Command) -> String {
        match (self.state, cmd) {
            (State::Idle, Command::InsertCoin(c)) => {
                self.state = State::Accepting { credit: c };
                format!("Idle -> Accepting: inserted {c}c (credit {c}c)")
            }
            (State::Accepting { credit }, Command::InsertCoin(c)) => {
                let next = credit + c;
                self.state = State::Accepting { credit: next };
                format!("Accepting: inserted {c}c (credit {credit}c -> {next}c)")
            }
            (State::Accepting { credit }, Command::Select(code)) => {
                let Some(idx) = self.find_item(code) else {
                    return format!("Accepting: unknown slot '{code}' (credit stays {credit}c)");
                };
                let (name, price, stock) = {
                    let item = &self.items[idx];
                    (item.name, item.price, item.stock)
                };
                if stock == 0 {
                    format!("Accepting: '{name}' is sold out (credit stays {credit}c)")
                } else if credit < price {
                    let short = price - credit;
                    format!("Accepting: '{name}' costs {price}c, need {short}c more")
                } else {
                    let change = credit - price;
                    self.items[idx].stock -= 1;
                    self.revenue += price;
                    self.state = State::Dispensing { item_idx: idx, change };
                    format!("Accepting -> Dispensing: '{name}' selected, change {change}c ready")
                }
            }
            (State::Dispensing { item_idx, change }, Command::TakeItem) => {
                let name = self.items[item_idx].name;
                self.state = State::Idle;
                format!("Dispensing -> Idle: collected '{name}' and {change}c change")
            }
            (State::Accepting { credit }, Command::Cancel) => {
                self.state = State::Idle;
                format!("Accepting -> Idle: canceled, refunded {credit}c")
            }
            (State::Idle, Command::Cancel) => "Idle: nothing to cancel".to_string(),
            (State::Idle, Command::Restock(code, qty)) => {
                if let Some(idx) = self.find_item(code) {
                    self.items[idx].stock += qty;
                    format!("Idle: restocked '{}' (+{qty}, now {})", self.items[idx].name, self.items[idx].stock)
                } else {
                    format!("Idle: cannot restock unknown slot '{code}'")
                }
            }
            (State::Idle, Command::Select(code)) => {
                format!("Idle: insert coins before selecting '{code}'")
            }
            (State::Dispensing { .. }, _) => {
                "Dispensing: take the dispensed item before next action".to_string()
            }
            (_, Command::TakeItem) => "No item waiting in tray".to_string(),
            (_, Command::Restock(..)) => "Finish active transaction before restocking".to_string(),
        }
    }
}

fn main() {
    let mut vm = VendingMachine::new();
    let script = [
        Command::Select("A1"),
        Command::InsertCoin(100),
        Command::Select("B2"),
        Command::InsertCoin(100),
        Command::Select("B2"),
        Command::InsertCoin(25),
        Command::TakeItem,
        Command::InsertCoin(200),
        Command::Select("B2"),
        Command::Cancel,
        Command::Restock("B2", 2),
        Command::InsertCoin(250),
        Command::Select("C3"),
        Command::TakeItem,
    ];

    println!("Vending Machine State Trace");
    println!("{}", "-".repeat(66));
    for (i, cmd) in script.into_iter().enumerate() {
        println!("{:>2}. {}", i + 1, vm.step(cmd));
    }

    println!("{}", "-".repeat(66));
    print!("Final stock:");
    for item in &vm.items {
        print!(" {}={}({})", item.code, item.name, item.stock);
    }
    println!(" | Revenue: ${}.{:02}", vm.revenue / 100, vm.revenue % 100);
}
