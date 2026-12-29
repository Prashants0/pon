fn main() {
    println!("{:x} {:x} {:x} {:x}", 0.1f64.cbrt().to_bits(), 5f64.cbrt().to_bits(), 0.4117825686931014f64.cbrt().to_bits(), 1e-310f64.cbrt().to_bits());
    println!("{:x} {:x} {:x} {:x}", 0.1f32.cbrt().to_bits(), 5f32.cbrt().to_bits(), 1e-40f32.cbrt().to_bits(), (-27f32).cbrt().to_bits());
    println!("{:?} {:?} {:?} {:?} {:?}", f64::NAN.cbrt(), f64::INFINITY.cbrt(), f64::NEG_INFINITY.cbrt(), (-0.0f64).cbrt(), 0f64.cbrt());
    for i in 1..200 { let x = i as f64 * 0.37; println!("{:x} {:x}", x.cbrt().to_bits(), (x as f32).cbrt().to_bits()); }
}
