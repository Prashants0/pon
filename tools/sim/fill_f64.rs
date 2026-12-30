fn main() {
    let from: Vec<f64> = (0..3000).map(|i| i as f64 * 0.37).collect();
    let mut list: Vec<f64> = Vec::new();
    let mut total = 0.0;
    for r in 0..20_000 {
        list.clear();
        let k = r as f64;
        list.extend(from.iter().map(|x| x * k + 1.0));
        total += list[r % 3000];
    }
    println!("{total}");
}
