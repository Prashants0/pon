// Sums of small numbers in a wider type
#[inline(never)]
fn sum(v: &[u16]) -> u32 { v.iter().map(|&b| b as u32).sum() }
fn main() {
    let data: Vec<u16> = (0u32..20000).map(|i| (i.wrapping_mul(2654435761) >> 9) as u16).collect();
    let mut total = 0i64;
    for k in 0..40000usize { total = total.wrapping_mul(3).wrapping_add(sum(&data[k % 7..]) as i64); }
    println!("{total}");
}
