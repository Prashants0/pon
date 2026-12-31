// LOW, ROUNDING DIFFERENCE (precision unspecified by std), --release only; older than d7084603.
// rustc -O turns powf(x, 2.0) into x * x, 8.0.powf(x) into exp2(3 * x) and powf(x, 0.5) into a square root; Tovi always calls pow/powf.
// Place: calls of CFn::Pow and CFn::PowF with one constant argument, in tovi_opt.
fn main() { let mut n = 0u64; for i in 1..3000 { let x = i as f32 / 77.0; n = n.wrapping_mul(31).wrapping_add((x.powf(2.0).to_bits() ^ 8.0f32.powf(x / 9.0).to_bits()) as u64); } println!("{n}"); }
