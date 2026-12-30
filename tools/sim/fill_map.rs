fn main() {
    let from: Vec<u32> = (0..4000u32).map(|i| i.wrapping_mul(2654435761)).collect();
    let mut total = 0u64;
    for r in 0..20_000u32 {
        let to: Vec<u32> = from.iter().map(|x| x ^ r).collect();
        total = total.wrapping_mul(31) + to[r as usize % 4000] as u64;
    }
    println!("{total}");
}
