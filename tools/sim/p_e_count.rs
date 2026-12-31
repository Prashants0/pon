fn main() {
    let data: Vec<u8> = (0u32..4_000_000).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
    let mut total = 0u64;
    for _ in 0..8 {
        total += data.iter().filter(|&&b| b == 10u8).count() as u64;
    }
    println!("{total}");
}
