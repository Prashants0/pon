fn main() { let x = std::env::args().count() as f64; if x > 5.0 { println!("{} {} {} {}", x.exp(), x.powf(1.5), x.ln(), (x as f32).log2()); } }
