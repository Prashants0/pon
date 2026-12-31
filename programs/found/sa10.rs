// ROUNDING DIFFERENCE (unspecified precision). Both modes, 4 lines differ. Line 9 Tovi 988523426, rustc 988523425.
// Place: Runtime version of sa08. The loop also reproduces with rustc -O.
fn main(){for i in 1..5001{let x=i as f32/5001.0;println!("{}",x.ln_1p().to_bits());}}
