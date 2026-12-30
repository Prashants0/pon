//! `hashmap!`, `btree!` and `strings!`: collections written as they look.
use std::collections::{BTreeMap, BTreeSet, HashMap};

macro_rules! hashmap {
    () => { HashMap::new() };
    ($($key:expr => $value:expr),+ $(,)?) => {{
        let mut map = HashMap::with_capacity(count!($($key),+));
        $(map.insert($key, $value);)+
        map
    }};
}

macro_rules! count {
    () => { 0usize };
    ($head:expr $(, $tail:expr)*) => { 1usize + count!($($tail),*) };
}

macro_rules! btree {
    ($($key:expr => $value:expr),* $(,)?) => {
        BTreeMap::from([$(($key, $value)),*])
    };
    ($($item:expr),* $(,)?) => {
        [$($item),*].into_iter().collect::<BTreeSet<_>>()
    };
}

macro_rules! strings {
    ($($s:expr),* $(,)?) => { vec![$($s.to_string()),*] };
}

fn prices() -> HashMap<&'static str, u32> {
    hashmap! {
        "apple" => 30,
        "bread" => 250,
        "cheese" => 799,
    }
}

fn total(prices: &HashMap<&str, u32>, basket: &[String]) -> Result<u32, String> {
    let mut sum = 0;
    for item in basket {
        match prices.get(item.as_str()) {
            Some(price) => sum += price,
            None => return Err(format!("no price for {item}")),
        }
    }
    Ok(sum)
}

fn main() {
    let prices = prices();
    let mut names: Vec<_> = prices.keys().copied().collect();
    names.sort();
    println!("{names:?} {}", prices.len());

    let basket = strings!["apple", "cheese", String::from("apple")];
    println!("{:?}", total(&prices, &basket));
    println!("{:?}", total(&prices, &strings!["bread", 'x', 12]));

    let empty: HashMap<i32, i32> = hashmap!();
    println!("{} {}", empty.len(), empty.is_empty());

    let map = "outer";
    let squares = hashmap!(1 => 1, 2 => 4, 3 => map.len() * map.len());
    println!("{} {map}", squares[&3]);

    let tree = btree! { 'b' => 2, 'a' => 1, 'c' => 3 };
    println!("{tree:?}");
    let set = btree![5, 3, 5, 1];
    println!("{set:?} {}", count!("one", "two", "three"));

    let nested = btree! {
        "even" => btree![2, 4, 6],
        "odd" => btree![1, 3],
    };
    for (name, numbers) in &nested {
        println!("{name}: {} numbers, sum {}", numbers.len(), numbers.iter().sum::<i32>());
    }
}
