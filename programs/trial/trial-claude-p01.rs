//! Stock report: totals per category and a low-stock warning.

use std::collections::BTreeMap;
use std::fmt;

const LOW_STOCK: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Category {
    Tools,
    Garden,
    Kitchen,
    Office,
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Category::Tools => "Tools",
            Category::Garden => "Garden",
            Category::Kitchen => "Kitchen",
            Category::Office => "Office",
        };
        f.pad(name)
    }
}

/// An amount of money in cents, so that sums stay exact.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Cents(u64);

impl fmt::Display for Cents {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&format!("{}.{:02}", self.0 / 100, self.0 % 100))
    }
}

struct Product {
    name: &'static str,
    category: Category,
    price: Cents,
    amount: u32,
}

impl Product {
    fn new(name: &'static str, category: Category, price: u64, amount: u32) -> Self {
        Self { name, category, price: Cents(price), amount }
    }

    fn value(&self) -> Cents {
        Cents(self.price.0 * u64::from(self.amount))
    }

    fn is_low(&self) -> bool {
        self.amount < LOW_STOCK
    }
}

#[derive(Default)]
struct Summary {
    products: usize,
    units: u32,
    value: Cents,
}

impl Summary {
    fn add(&mut self, product: &Product) {
        self.products += 1;
        self.units += product.amount;
        self.value.0 += product.value().0;
    }
}

fn summarize(products: &[Product]) -> Vec<(Category, Summary)> {
    let mut by_category: BTreeMap<Category, Summary> = BTreeMap::new();
    for product in products {
        by_category.entry(product.category).or_default().add(product);
    }
    let mut rows: Vec<_> = by_category.into_iter().collect();
    rows.sort_by(|a, b| b.1.value.cmp(&a.1.value));
    rows
}

fn main() {
    let products = [
        Product::new("Hammer", Category::Tools, 1899, 24),
        Product::new("Cordless drill", Category::Tools, 8950, 6),
        Product::new("Screwdriver set", Category::Tools, 2475, 31),
        Product::new("Watering can", Category::Garden, 1250, 18),
        Product::new("Rake", Category::Garden, 1599, 3),
        Product::new("Flower pot", Category::Garden, 425, 120),
        Product::new("Chef's knife", Category::Kitchen, 5490, 12),
        Product::new("Cutting board", Category::Kitchen, 2199, 0),
        Product::new("Saucepan", Category::Kitchen, 3995, 15),
        Product::new("Stapler", Category::Office, 899, 44),
        Product::new("Paper, 500 sheets", Category::Office, 549, 9),
    ];

    println!("{:<10} {:>8} {:>6} {:>10}", "Category", "Products", "Units", "Value");
    let rows = summarize(&products);
    for (category, summary) in &rows {
        println!(
            "{:<10} {:>8} {:>6} {:>10}",
            category, summary.products, summary.units, summary.value
        );
    }
    let total = Cents(rows.iter().map(|(_, s)| s.value.0).sum());
    let units: u32 = rows.iter().map(|(_, s)| s.units).sum();
    println!("{:<10} {:>8} {:>6} {:>10}", "Total", products.len(), units, total);

    if let Some(top) = products.iter().max_by_key(|p| p.value()) {
        println!("\nMost valuable stock: {} ({})", top.name, top.value());
    }

    let mut low: Vec<&Product> = products.iter().filter(|p| p.is_low()).collect();
    low.sort_by_key(|p| (p.amount, p.name));
    println!("\nLow stock (fewer than {LOW_STOCK}):");
    for product in low {
        let note = match product.amount {
            0 => "SOLD OUT".to_string(),
            n => format!("{n} left"),
        };
        println!("  {:<18} {:<8} {}", product.name, product.category, note);
    }
}
