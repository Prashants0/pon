use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone)]
struct Lot {
    lot_id: u32,
    qty: u32,
    unit_cost_cents: u32,
}

struct SkuState {
    reorder_point: u32,
    lots: VecDeque<Lot>,
    reserved: u32,
    shipped_units: u32,
    cogs_cents: u64,
}

impl SkuState {
    fn on_hand(&self) -> u32 {
        self.lots.iter().map(|l| l.qty).sum()
    }

    fn available(&self) -> u32 {
        self.on_hand().saturating_sub(self.reserved)
    }
}

struct Warehouse {
    skus: BTreeMap<String, SkuState>,
    next_lot: u32,
    alerts: Vec<String>,
}

impl Warehouse {
    fn new() -> Self {
        Self {
            skus: BTreeMap::new(),
            next_lot: 1,
            alerts: Vec::new(),
        }
    }

    fn register(&mut self, sku: &str, reorder_point: u32) {
        self.skus.insert(
            sku.to_string(),
            SkuState {
                reorder_point,
                lots: VecDeque::new(),
                reserved: 0,
                shipped_units: 0,
                cogs_cents: 0,
            },
        );
    }

    fn restock(&mut self, sku: &str, qty: u32, unit_cost_cents: u32) {
        let lot_id = self.next_lot;
        self.next_lot += 1;
        let st = self.skus.get_mut(sku).expect("unknown sku");
        st.lots.push_back(Lot { lot_id, qty, unit_cost_cents });
    }

    fn reserve(&mut self, sku: &str, qty: u32) -> Result<(), String> {
        let st = self.skus.get_mut(sku).ok_or_else(|| format!("no sku {sku}"))?;
        if st.available() < qty {
            return Err(format!("shortage on {sku}: want {qty}, avail {}", st.available()));
        }
        st.reserved += qty;
        Ok(())
    }

    fn ship_reserved(&mut self, sku: &str, mut qty: u32) -> Result<u64, String> {
        let st = self.skus.get_mut(sku).ok_or_else(|| format!("no sku {sku}"))?;
        if st.reserved < qty {
            return Err(format!("unreserved ship on {sku}"));
        }
        st.reserved -= qty;
        st.shipped_units += qty;
        let mut cost = 0u64;
        while qty > 0 {
            let front = st.lots.front_mut().expect("lot underflow");
            let take = front.qty.min(qty);
            front.qty -= take;
            qty -= take;
            cost += take as u64 * front.unit_cost_cents as u64;
            if front.qty == 0 {
                let _ = st.lots.pop_front();
            }
        }
        st.cogs_cents += cost;
        if st.available() <= st.reorder_point {
            self.alerts.push(format!("REORDER {sku} avail={}", st.available()));
        }
        Ok(cost)
    }
}

fn main() {
    let mut wh = Warehouse::new();
    wh.register("BOLT-M6", 20);
    wh.register("NUT-M6", 15);

    wh.restock("BOLT-M6", 30, 12);
    wh.restock("BOLT-M6", 40, 15);
    wh.restock("NUT-M6", 25, 8);

    wh.reserve("BOLT-M6", 50).unwrap();
    let c1 = wh.ship_reserved("BOLT-M6", 35).unwrap();
    println!("ship1 cost={c1}");
    println!("reserve fail: {:?}", wh.reserve("BOLT-M6", 30));
    wh.reserve("NUT-M6", 12).unwrap();
    let c2 = wh.ship_reserved("NUT-M6", 12).unwrap();
    println!("ship2 cost={c2}");

    for (sku, st) in &wh.skus {
        println!(
            "{sku}: on_hand={} reserved={} shipped={} cogs={} lots={}",
            st.on_hand(),
            st.reserved,
            st.shipped_units,
            st.cogs_cents,
            st.lots.len()
        );
    }
    for a in &wh.alerts {
        println!("ALERT: {a}");
    }
}
