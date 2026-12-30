// Sums of small numbers in a wider type
#[inline(never)]
fn sum(v: &[u8]) -> u64 { v.iter().map(|&b| b as u64).sum() }
fn main() {
    let data: Vec<u8> = (0u32..40000).map(|i| (i.wrapping_mul(2654435761) >> 9) as u8).collect();
    let mut total = 0i64;
    for k in 0..40000usize { total = total.wrapping_mul(3).wrapping_add(sum(&data[k % 7..]) as i64); }
    println!("{total}");
}
