// ROUNDING DIFFERENCE (unspecified precision). Debug Tovi 988523426 vs rustc 988523425. With -O rustc also gives 988523426.
// Place: std.tovi f32::ln_1p calls f64 log1p then narrows instead of calling log1pf.
fn main(){let x=9.0f32/5001.0;println!("{}",x.ln_1p().to_bits());}
