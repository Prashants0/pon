fn main() {
    let mut total = 0u64;
    for r in 0..60u32 {
        let data: Vec<u8> = (0u32..400_000).map(|i| ((i ^ r).wrapping_mul(2654435761) >> 24) as u8).collect();
        total = total.wrapping_mul(31) + data[r as usize * 1000] as u64 + data.len() as u64;
    }
    println!("{total}");
}
