use std::time::Duration;
fn main() { let ds = [Duration::from_millis(1500), Duration::from_nanos(123456789), Duration::new(86399, 999999999), Duration::new(1, 1), Duration::from_micros(7)]; for d in ds { for f in [0.1f32, 1.5, 3.3, 0.333, 7.77] { println!("{:?} {:?} {:?} {:?} {}", d.mul_f32(f), d.div_f32(f), d.mul_f64(f as f64), Duration::from_secs_f32(f), d.as_secs_f32()); } } }
