use std::collections::BTreeMap;

const LOW_STOCK_LIMIT: u32 = 5;

struct Product {
    sku: &'static str,
    name: &'static str,
    category: &'static str,
    price_cents: u64,
    quantity: u32,
}

impl Product {
    fn total_value_cents(&self) -> u64 {
        self.price_cents * u64::from(self.quantity)
    }

    fn is_low_stock(&self) -> bool {
        self.quantity <= LOW_STOCK_LIMIT
    }
}

#[derive(Default)]
struct CategorySummary {
    sku_count: usize,
    total_units: u32,
    total_cents: u64,
}

fn format_dollars(cents: u64) -> String {
    format!("${}.{:02}", cents / 100, cents % 100)
}

fn inventory() -> Vec<Product> {
    vec![
        Product { sku: "HW-101", name: "Mechanical Keyboard", category: "Hardware", price_cents: 12950, quantity: 14 },
        Product { sku: "HW-104", name: "USB-C Dock", category: "Hardware", price_cents: 8900, quantity: 3 },
        Product { sku: "HW-109", name: "27in Monitor", category: "Hardware", price_cents: 34900, quantity: 6 },
        Product { sku: "OF-201", name: "Ergonomic Chair", category: "Furniture", price_cents: 42000, quantity: 2 },
        Product { sku: "OF-205", name: "Standing Desk", category: "Furniture", price_cents: 58500, quantity: 5 },
        Product { sku: "ST-301", name: "Dot-Grid Notebook", category: "Stationery", price_cents: 1450, quantity: 42 },
        Product { sku: "ST-308", name: "Fountain Pen Ink", category: "Stationery", price_cents: 1800, quantity: 4 },
        Product { sku: "ST-312", name: "Archival Marker Set", category: "Stationery", price_cents: 2250, quantity: 19 },
        Product { sku: "AU-402", name: "Studio Headphones", category: "Audio", price_cents: 19900, quantity: 8 },
        Product { sku: "AU-411", name: "USB Condenser Mic", category: "Audio", price_cents: 11500, quantity: 1 },
    ]
}

fn summarize_by_category(products: &[Product]) -> Vec<(&'static str, CategorySummary)> {
    let mut map: BTreeMap<&'static str, CategorySummary> = BTreeMap::new();
    for item in products {
        let entry = map.entry(item.category).or_default();
        entry.sku_count += 1;
        entry.total_units += item.quantity;
        entry.total_cents += item.total_value_cents();
    }

    let mut rows: Vec<_> = map.into_iter().collect();
    rows.sort_by(|(cat_a, a), (cat_b, b)| {
        b.total_cents
            .cmp(&a.total_cents)
            .then_with(|| cat_a.cmp(cat_b))
    });
    rows
}

fn main() {
    let products = inventory();
    let summaries = summarize_by_category(&products);

    let mut grand_units = 0u32;
    let mut grand_cents = 0u64;

    println!("Stock Report by Category (sorted by value)");
    println!("{:<12} {:>5} {:>7} {:>12}", "Category", "SKUs", "Units", "Total Value");
    println!("{}", "-".repeat(40));

    for (category, stats) in &summaries {
        grand_units += stats.total_units;
        grand_cents += stats.total_cents;
        println!(
            "{:<12} {:>5} {:>7} {:>12}",
            category,
            stats.sku_count,
            stats.total_units,
            format_dollars(stats.total_cents),
        );
    }

    println!("{}", "-".repeat(40));
    println!(
        "{:<12} {:>5} {:>7} {:>12}",
        "TOTAL",
        products.len(),
        grand_units,
        format_dollars(grand_cents),
    );

    let mut low_stock: Vec<&Product> = products.iter().filter(|p| p.is_low_stock()).collect();
    low_stock.sort_by(|a, b| a.quantity.cmp(&b.quantity).then_with(|| a.sku.cmp(b.sku)));

    println!();
    println!("Low Stock Warnings (<= {LOW_STOCK_LIMIT} units):");
    for item in low_stock {
        println!(
            "  [LOW] {} {:<20} ({:<10}) qty={} @ {}",
            item.sku,
            item.name,
            item.category,
            item.quantity,
            format_dollars(item.price_cents),
        );
    }
}
