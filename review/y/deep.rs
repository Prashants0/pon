#[inline(never)] fn down(n: u64, a: f64) -> u64 { let b = [n as u8; 3000]; if n == 0 { return a as u64; } down(n - 1, a + 1.0) + b[(n % 3000) as usize] as u64 }
#[inline(never)] fn thin(n: u64) -> u64 { if n == 0 { 1 } else { thin(n - 1).wrapping_mul(3) ^ n } }
#[inline(never)] fn wide(n: u64) -> u64 { let mut b = [n; 40000]; b[(n * 77 % 40000) as usize] = 5; if n == 0 { return b[0]; } wide(n - 1) + b[(n % 40000) as usize] }
fn main() {
    println!("{} {} {}", down(2000, 0.5), thin(100000), wide(20));
    let k = std::env::args().count() as u64;
    if k == 2 { println!("{}", down(u64::MAX - 1, 0.5)); }
    if k == 3 { println!("{}", thin(u64::MAX - 1)); }
    if k == 4 { println!("{}", wide(1 << 40)); }
}
