fn main() {
    let data: Vec<u8> = (0u32..4_000_000).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
    let mut total = 0u64;
    for _ in 0..8 {
        let (mut a, mut b) = (1u32, 0u32); for chunk in data.chunks(5552) { for &byte in chunk { a += u32::from(byte); b += a; } a %= 65521; b %= 65521; } total += (a + b) as u64;
    }
    println!("{total}");
}
