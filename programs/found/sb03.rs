// LOW, ROUNDING DIFFERENCE (precision unspecified by std), --release only; older than d7084603.
// rustc -O folds powi of two constants with one rounding, Pon multiplies as rustc's debug build does.
// Place: std.pon f32::powi and f64::powi.
fn main() { println!("{} {}", 0.1f64.powi(7).to_bits(), 0.3f32.powi(-7).to_bits()); }
