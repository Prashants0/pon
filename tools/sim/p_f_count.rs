fn main() {
    let data: Vec<u8> = vec![7u8; 60_000];
    let mut total = 0u64;
    for round in 0..300usize {
        total += data[..round * 200].iter().filter(|&&b| b == 10u8).count() as u64;
    }
    println!("{total}");
}
