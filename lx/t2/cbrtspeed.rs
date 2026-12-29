fn main() {
    let m: u32 = std::env::args().nth(1).unwrap().parse().unwrap(); let n = 20_000_000u64; let mut t = 0f64; let mut s = 0f32;
    let f = |i: u64| f64::from_bits((i.wrapping_mul(0x9e3779b97f4a7c15) >> 12) | (1000 + i % 60) << 52);
    for i in 0..n { let x = f(i); match m { 0 => t += x, 1 => t += x.cbrt(), 2 => s += (x as f32).cbrt(), 3 => t += (i as f64).cbrt(), _ => t += f64::from_bits(i * 7919).cbrt() } }
    println!("{:x} {:x}", t.to_bits(), s.to_bits());
}
