// ROUNDING DIFFERENCE (unspecified precision). Release only, 59 lines differ. Line 1210 sin bits Tovi 4597800442419184935, rustc -O 4597800442419184936.
// Place: Paired sin/cos in a loop. The single constant expression agrees.
fn main(){for i in 1..5001{let x=i as f64/5001.0;println!("{} {}",x.sin().to_bits(),x.cos().to_bits());}}
