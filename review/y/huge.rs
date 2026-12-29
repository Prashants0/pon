#[inline(never)] fn big(n: usize) -> u8 { let mut b = [1u8; 3_000_000_000]; b[n] = 7; b[n + 1] + b[n] }
fn main() { let k = std::env::args().count(); println!("start"); println!("{}", big(k)); }
