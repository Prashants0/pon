// Many short sums and counts, as of the words and lines of a text
#[inline(never)]
fn sum(v: &[u8]) -> u32 { v.iter().map(|&b| b as u32).sum() }
fn main() {
    let data: Vec<u8> = (0u32..4000).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
    let mut total = 0u32;
    for _ in 0..4000 { let mut at = 0; for i in 0..150 { let n = i * 7 % 41; total = total.wrapping_mul(3) ^ sum(&data[at..at + n]); at += n; } }
    println!("{total}");
}
