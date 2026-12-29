use std::collections::BTreeMap;

struct Product {
    category: &'static str,
    name: &'static str,
    cents: u64,
    quantity: u64,
}

#[derive(Default)]
struct Total {
    units: u64,
    value: u64,
}

fn money(cents: u64) -> String {
    format!("${}.{:02}", cents / 100, cents % 100)
}

fn main() {
    let products = [
        ("Paper", "Notebook", 425, 6),
        ("Tools", "Ruler", 180, 0),
        ("Ink", "Blue cartridge", 750, 4),
        ("Tools", "Scissors", 625, 7),
        ("Paper", "Index cards", 215, 2),
        ("Ink", "Black cartridge", 850, 12),
        ("Paper", "Envelopes", 300, 5),
    ]
    .map(|(category, name, cents, quantity)| Product {
        category,
        name,
        cents,
        quantity,
    });

    let mut totals = BTreeMap::new();
    for item in &products {
        let subtotal: &mut Total = totals.entry(item.category).or_default();
        subtotal.units += item.quantity;
        subtotal.value += item.quantity * item.cents;
    }

    println!("{:<12} {:>6} {:>10}", "Category", "Units", "Value");
    let mut grand = Total::default();
    for (category, total) in totals {
        println!("{category:<12} {:>6} {:>10}", total.units, money(total.value));
        grand.units += total.units;
        grand.value += total.value;
    }
    println!("{:<12} {:>6} {:>10}", "All", grand.units, money(grand.value));

    const MINIMUM: u64 = 5;
    println!("\nLow stock (below {MINIMUM})");
    for item in products.iter().filter(|p| p.quantity < MINIMUM) {
        println!(
            "{}: {} left, order at least {}",
            item.name,
            item.quantity,
            MINIMUM - item.quantity
        );
    }
}
