// A stock of goods behind a trait with associated types, so that the same service works with two stores.
use std::collections::{BTreeMap, HashMap};
use std::fmt::{self, Debug, Display};

trait Entity: Clone + Debug {
    type Id: Copy + Eq + std::hash::Hash + Ord + Display + Debug;
    fn id(&self) -> Self::Id;
}

trait Repository {
    type Item: Entity;
    type Error: Display;

    fn insert(&mut self, item: Self::Item) -> Result<(), Self::Error>;
    fn get(&self, id: <Self::Item as Entity>::Id) -> Option<&Self::Item>;
    fn update<F>(&mut self, id: <Self::Item as Entity>::Id, change: F) -> Result<(), Self::Error>
    where
        F: FnOnce(&mut Self::Item);
    fn all(&self) -> Box<dyn Iterator<Item = &Self::Item> + '_>;

    fn count(&self) -> usize {
        self.all().count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Sku(u32);

impl Display for Sku {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SKU-{:05}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Product {
    sku: Sku,
    name: String,
    stock: u32,
    reorder_at: u32,
    price_cents: u32,
}

impl Entity for Product {
    type Id = Sku;
    fn id(&self) -> Sku {
        self.sku
    }
}

#[derive(Debug, PartialEq)]
enum StoreError<Id> {
    Duplicate(Id),
    Missing(Id),
    Full { capacity: usize },
}

impl<Id: Display> Display for StoreError<Id> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Duplicate(id) => write!(f, "{id} is there already"),
            StoreError::Missing(id) => write!(f, "{id} is not known"),
            StoreError::Full { capacity } => write!(f, "the store holds only {capacity} items"),
        }
    }
}

struct MapStore<T: Entity> {
    items: HashMap<T::Id, T>,
}

impl<T: Entity> Default for MapStore<T> {
    fn default() -> Self {
        MapStore { items: HashMap::new() }
    }
}

impl<T: Entity> Repository for MapStore<T> {
    type Item = T;
    type Error = StoreError<T::Id>;

    fn insert(&mut self, item: T) -> Result<(), Self::Error> {
        if self.items.contains_key(&item.id()) {
            return Err(StoreError::Duplicate(item.id()));
        }
        self.items.insert(item.id(), item);
        Ok(())
    }
    fn get(&self, id: T::Id) -> Option<&T> {
        self.items.get(&id)
    }
    fn update<F: FnOnce(&mut T)>(&mut self, id: T::Id, change: F) -> Result<(), Self::Error> {
        self.items.get_mut(&id).map(change).ok_or(StoreError::Missing(id))
    }
    fn all(&self) -> Box<dyn Iterator<Item = &T> + '_> {
        let mut items: Vec<&T> = self.items.values().collect();
        items.sort_by_key(|i| i.id());
        Box::new(items.into_iter())
    }
}

/// Keeps its items sorted in a vector and has room for only so many.
struct SmallStore<T: Entity, const N: usize> {
    items: Vec<T>,
}

impl<T: Entity, const N: usize> SmallStore<T, N> {
    fn new() -> Self {
        SmallStore { items: Vec::with_capacity(N) }
    }
    fn position(&self, id: T::Id) -> Result<usize, usize> {
        self.items.binary_search_by_key(&id, Entity::id)
    }
}

impl<T: Entity, const N: usize> Repository for SmallStore<T, N> {
    type Item = T;
    type Error = StoreError<T::Id>;

    fn insert(&mut self, item: T) -> Result<(), Self::Error> {
        match self.position(item.id()) {
            Ok(_) => Err(StoreError::Duplicate(item.id())),
            Err(_) if self.items.len() == N => Err(StoreError::Full { capacity: N }),
            Err(at) => {
                self.items.insert(at, item);
                Ok(())
            }
        }
    }
    fn get(&self, id: T::Id) -> Option<&T> {
        self.position(id).ok().map(|i| &self.items[i])
    }
    fn update<F: FnOnce(&mut T)>(&mut self, id: T::Id, change: F) -> Result<(), Self::Error> {
        let at = self.position(id).map_err(|_| StoreError::Missing(id))?;
        change(&mut self.items[at]);
        Ok(())
    }
    fn all(&self) -> Box<dyn Iterator<Item = &T> + '_> {
        Box::new(self.items.iter())
    }
    fn count(&self) -> usize {
        self.items.len()
    }
}

#[derive(Debug)]
enum OrderError<E> {
    Store(E),
    NotEnough { sku: Sku, wanted: u32, have: u32 },
    Empty,
}

impl<E: Display> Display for OrderError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OrderError::Store(e) => write!(f, "store: {e}"),
            OrderError::NotEnough { sku, wanted, have } => write!(f, "{sku}: {wanted} wanted, {have} in stock"),
            OrderError::Empty => f.write_str("the order is empty"),
        }
    }
}

struct Warehouse<R> {
    store: R,
    log: Vec<String>,
}

impl<R> Warehouse<R>
where
    R: Repository<Item = Product>,
{
    fn new(store: R) -> Self {
        Warehouse { store, log: Vec::new() }
    }

    fn receive(&mut self, sku: Sku, name: &str, units: u32, price_cents: u32) -> Result<(), OrderError<R::Error>> {
        if self.store.get(sku).is_some() {
            self.store.update(sku, |p| p.stock += units).map_err(OrderError::Store)?;
        } else {
            let product = Product { sku, name: name.to_string(), stock: units, reorder_at: 5, price_cents };
            self.store.insert(product).map_err(OrderError::Store)?;
        }
        self.log.push(format!("+{units} {sku}"));
        Ok(())
    }

    /// All lines of an order are taken, or none.
    fn ship(&mut self, lines: &[(Sku, u32)]) -> Result<u64, OrderError<R::Error>> {
        if lines.is_empty() {
            return Err(OrderError::Empty);
        }
        let mut wanted: BTreeMap<Sku, u32> = BTreeMap::new();
        for &(sku, units) in lines {
            *wanted.entry(sku).or_insert(0) += units;
        }
        let mut total = 0u64;
        for (&sku, &units) in &wanted {
            let product = self.store.get(sku).ok_or_else(|| OrderError::NotEnough { sku, wanted: units, have: 0 })?;
            if product.stock < units {
                return Err(OrderError::NotEnough { sku, wanted: units, have: product.stock });
            }
            total += units as u64 * product.price_cents as u64;
        }
        for (sku, units) in wanted {
            self.store.update(sku, |p| p.stock -= units).map_err(OrderError::Store)?;
            self.log.push(format!("-{units} {sku}"));
        }
        Ok(total)
    }

    fn to_reorder(&self) -> impl Iterator<Item = &Product> {
        self.store.all().filter(|p| p.stock <= p.reorder_at)
    }

    fn value(&self) -> u64 {
        self.store.all().map(|p| p.stock as u64 * p.price_cents as u64).sum()
    }
}

fn scenario<R: Repository<Item = Product>>(title: &str, store: R) {
    println!("--- {title} ---");
    let mut w = Warehouse::new(store);
    let deliveries = [(Sku(17), "bolt M8", 400, 12), (Sku(3), "hinge", 40, 349), (Sku(250), "door", 6, 12900), (Sku(17), "bolt M8", 100, 12), (Sku(99), "handle", 25, 799), (Sku(42), "lock", 3, 4550)];
    for (sku, name, units, price) in deliveries {
        if let Err(e) = w.receive(sku, name, units, price) {
            println!("receive {name}: {e}");
        }
    }
    println!("{} products, value {:.2}", w.store.count(), w.value() as f64 / 100.0);
    let orders: [&[(Sku, u32)]; 6] = [&[(Sku(17), 120), (Sku(3), 4)], &[(Sku(250), 2), (Sku(17), 30), (Sku(250), 3)], &[(Sku(3), 37)], &[], &[(Sku(17), 10), (Sku(7), 1)], &[(Sku(99), 22), (Sku(42), 1)]];
    for (n, order) in orders.iter().enumerate() {
        match w.ship(order) {
            Ok(total) => println!("order {}: shipped for {}.{:02}", n + 1, total / 100, total % 100),
            Err(e) => println!("order {}: refused: {e}", n + 1),
        }
    }
    for p in w.store.all() {
        println!("  {} {:<8} {:>4} x {:>7.2}", p.sku, p.name, p.stock, p.price_cents as f64 / 100.0);
    }
    let low: Vec<String> = w.to_reorder().map(|p| format!("{} ({})", p.name, p.stock)).collect();
    println!("reorder: {}", low.join(", "));
    println!("log: {}", w.log.join(" "));
    println!("update of an unknown one: {}", w.store.update(Sku(1), |p| p.stock = 0).map_err(|e| e.to_string()).unwrap_err());
}

fn main() {
    scenario("map store", MapStore::default());
    scenario("small store", SmallStore::<Product, 4>::new());
}
