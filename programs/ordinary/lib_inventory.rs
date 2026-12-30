use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;
use std::num::NonZeroU32;
use std::rc::{Rc, Weak};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Money(i64);
impl fmt::Display for Money { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { let s = format!("{}{}.{:02}", if self.0 < 0 { "-" } else { "" }, self.0.abs() / 100, self.0.abs() % 100); f.pad_integral(true, "", &s) } }
impl std::iter::Sum for Money { fn sum<I: Iterator<Item = Money>>(i: I) -> Money { Money(i.map(|m| m.0).sum()) } }
impl std::ops::Mul<NonZeroU32> for Money { type Output = Money; fn mul(self, n: NonZeroU32) -> Money { Money(self.0 * i64::from(n.get())) } }
impl std::ops::Sub for Money { type Output = Money; fn sub(self, o: Money) -> Money { Money(self.0 - o.0) } }

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Category { Tool, Food { days: u16 }, Other(String) }
#[derive(Debug)]
struct Item { sku: String, price: Money, category: Category, stock: Cell<u32>, supplier: RefCell<Weak<Supplier>> }
#[derive(Debug)]
struct Supplier { name: String, items: RefCell<Vec<Rc<Item>>> }

trait Discount { fn apply(&self, line: &Line) -> Option<Money>; fn name(&self) -> String { "discount".to_string() } }
struct Percent(u8, Option<Category>);
struct Bulk { least: u32, off: Money }
impl Discount for Percent {
    fn apply(&self, l: &Line) -> Option<Money> { self.1.as_ref().is_none_or(|c| *c == l.item.category).then(|| Money(l.total().0 * self.0 as i64 / 100)) }
    fn name(&self) -> String { format!("{}% off", self.0) }
}
impl Discount for Bulk { fn apply(&self, l: &Line) -> Option<Money> { if l.count.get() >= self.least { Some(self.off) } else { None } } }
impl<F> Discount for F where F: Fn(&Line) -> Option<Money> { fn apply(&self, l: &Line) -> Option<Money> { self(l) } }

#[derive(Clone)]
struct Line { item: Rc<Item>, count: NonZeroU32 }
impl Line { fn total(&self) -> Money { self.item.price * self.count } }

#[derive(Debug, PartialEq, Eq)]
enum OrderError { Unknown(String), OutOfStock { sku: String, wanted: u32, have: u32 }, Nothing }
impl fmt::Display for OrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use OrderError::*;
        match self { Unknown(s) => write!(f, "unknown item `{s}`"), OutOfStock { sku, wanted, have } => write!(f, "{wanted} x {sku} wanted, {have} there"), Nothing => write!(f, "empty order") }
    }
}
#[derive(Default)]
struct Shop { items: HashMap<String, Rc<Item>>, discounts: Vec<Box<dyn Discount>>, log: RefCell<VecDeque<String>> }
impl Shop {
    const LOG: usize = 4;
    fn note(&self, s: impl Into<String>) { let mut l = self.log.borrow_mut(); if l.len() == Self::LOG { l.pop_front(); } l.push_back(s.into()); }
    fn add(&mut self, s: &Rc<Supplier>, sku: &str, price: i64, category: Category, stock: u32) {
        let item = Rc::new(Item { sku: sku.to_owned(), price: Money(price), category, stock: Cell::new(stock), supplier: RefCell::new(Weak::new()) });
        *item.supplier.borrow_mut() = Rc::downgrade(s);
        s.items.borrow_mut().push(Rc::clone(&item));
        if let Some(old) = self.items.insert(sku.to_string(), item) { self.note(format!("replaced {} at {}", old.sku, old.price)); }
    }
    fn order(&self, wanted: &[(&str, u32)]) -> Result<(Vec<Line>, Money), OrderError> {
        let lines = wanted.iter().filter_map(|&(s, n)| Some((s, NonZeroU32::new(n)?))).map(|(sku, count)| {
            let item = self.items.get(sku).ok_or_else(|| OrderError::Unknown(sku.into()))?;
            let have = item.stock.get();
            if have < count.get() { return Err(OrderError::OutOfStock { sku: sku.into(), wanted: count.get(), have }); }
            Ok(Line { item: item.clone(), count })
        }).collect::<Result<Vec<_>, _>>().inspect_err(|e| self.note(e.to_string()))?;
        if lines.is_empty() { return Err(OrderError::Nothing) }
        for l in &lines { l.item.stock.set(l.item.stock.get() - l.count.get()); }
        let total = lines.iter().map(|l| l.total() - self.discounts.iter().filter_map(|d| d.apply(l)).max().unwrap_or(Money(0))).sum();
        self.note(format!("sold {} for {total}", lines.len()));
        Ok((lines, total))
    }
}
impl Drop for Supplier { fn drop(&mut self) { println!("{} closes with {} items", self.name, self.items.get_mut().len()); } }

fn main() {
    let mut shop = Shop::default();
    let acme = Rc::new(Supplier { name: "Acme".into(), items: Default::default() });
    let farm = Rc::new(Supplier { name: "Farm".into(), items: RefCell::new(Vec::new()) });
    shop.add(&acme, "hammer", 1999, Category::Tool, 10);
    shop.add(&acme, "nails", 5, Category::Other("small".into()), 1000);
    shop.add(&farm, "apple", 45, Category::Food { days: 14 }, 200);
    shop.add(&farm, "milk", 129, Category::Food { days: 5 }, 3);
    shop.add(&acme, "hammer", 2099, Category::Tool, 8);
    shop.discounts.push(Box::new(Percent(10, Some(Category::Tool))));
    shop.discounts.push(Box::new(Bulk { least: 100, off: Money(50) }));
    shop.discounts.push(Box::new(|l: &Line| match l.item.category { Category::Food { days } if days < 7 => Some(Money(l.total().0 / 2)), _ => None }));
    println!("{:?}", shop.discounts.iter().map(|d| d.name()).collect::<Vec<_>>());
    let orders: [&[(&str, u32)]; 6] = [&[("hammer", 1), ("nails", 100)], &[("milk", 2)], &[("milk", 2)], &[("saw", 1)], &[("apple", 0)], &[("apple", 150), ("hammer", 7)]];
    for (i, o) in orders.iter().enumerate() {
        match shop.order(o) {
            Ok((lines, total)) => { println!("#{i}: {total:>10}"); for l in lines { println!("    {:<8}{:>5} x {:>6} = {:>8}", l.item.sku, l.count, l.item.price, l.total()); } }
            Err(e) => println!("#{i}: {e}"),
        }
    }
    println!("{:#?}", shop.log.borrow());
    let by: BTreeMap<Category, Vec<&str>> = shop.items.values().fold(BTreeMap::new(), |mut m, i| { m.entry(i.category.clone()).or_insert_with(Vec::new).push(i.sku.as_str()); m }).into_iter().map(|(k, mut v)| { v.sort_unstable(); (k, v) }).collect();
    println!("{by:?}");
    println!("{} {} {}", Rc::strong_count(&shop.items["milk"]), Rc::weak_count(&acme), acme.items.borrow().len());
    let milk = shop.items["milk"].clone();
    println!("{:?}", milk.supplier.borrow().upgrade().map(|s| s.name.clone()));
    drop(farm);
    println!("{:?} {}", milk.supplier.borrow().upgrade().is_none(), Rc::strong_count(&milk));
    println!("{:?}", shop.items.remove("nails").map(|i| Rc::try_unwrap(i).map(|i| i.price).map_err(|i| Rc::strong_count(&i))));
    println!("{:>8}|{:<8}|{:^+9}|{}", Money(-5), Money(100), Money(12345), Money(-99999));
}
