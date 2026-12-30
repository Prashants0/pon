// Sums of small numbers in a wider type
#[inline(never)]
fn sum(v: &[i32]) -> i64 { v.iter().map(|&b| b as i64).sum() }
fn main() {
    let data: Vec<i32> = (0u32..10000).map(|i| (i.wrapping_mul(2654435761) >> 9) as i32).collect();
    let mut total = 0i64;
    for k in 0..40000usize { total = total.wrapping_mul(3).wrapping_add(sum(&data[k % 7..]) as i64); }
    println!("{total}");
}
