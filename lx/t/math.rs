struct R(u64);
impl R { fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 } }
fn show_f64(name: &str, x: f64, y: f64, v: f64) { if v.is_nan() { println!("{name} {:x} {:x} NaN", x.to_bits(), y.to_bits()); } else { println!("{name} {:x} {:x} {:x}", x.to_bits(), y.to_bits(), v.to_bits()); } }
fn all_f64(x: f64, y: f64) {
    show_f64("f64.exp", x, y, x.exp());
    show_f64("f64.exp2", x, y, x.exp2());
    show_f64("f64.exp_m1", x, y, x.exp_m1());
    show_f64("f64.ln", x, y, x.ln());
    show_f64("f64.log2", x, y, x.log2());
    show_f64("f64.log10", x, y, x.log10());
    show_f64("f64.ln_1p", x, y, x.ln_1p());
    show_f64("f64.sin", x, y, x.sin());
    show_f64("f64.cos", x, y, x.cos());
    show_f64("f64.tan", x, y, x.tan());
    show_f64("f64.asin", x, y, x.asin());
    show_f64("f64.acos", x, y, x.acos());
    show_f64("f64.atan", x, y, x.atan());
    show_f64("f64.sinh", x, y, x.sinh());
    show_f64("f64.cosh", x, y, x.cosh());
    show_f64("f64.tanh", x, y, x.tanh());
    show_f64("f64.sqrt", x, y, x.sqrt());
    show_f64("f64.cbrt", x, y, x.cbrt());
    show_f64("f64.floor", x, y, x.floor());
    show_f64("f64.ceil", x, y, x.ceil());
    show_f64("f64.round", x, y, x.round());
    show_f64("f64.trunc", x, y, x.trunc());
    show_f64("f64.fract", x, y, x.fract());
    show_f64("f64.recip", x, y, x.recip());
    show_f64("f64.to_degrees", x, y, x.to_degrees());
    show_f64("f64.to_radians", x, y, x.to_radians());
    show_f64("f64.signum", x, y, x.signum());
    show_f64("f64.abs", x, y, x.abs());
    show_f64("f64.powf", x, y, x.powf(y));
    show_f64("f64.atan2", x, y, x.atan2(y));
    show_f64("f64.hypot", x, y, x.hypot(y));
    show_f64("f64.rem_euclid", x, y, x.rem_euclid(y));
    show_f64("f64.div_euclid", x, y, x.div_euclid(y));
    show_f64("f64.copysign", x, y, x.copysign(y));
    show_f64("f64.min", x, y, x.min(y));
    show_f64("f64.max", x, y, x.max(y));
    show_f64("f64.%", x, y, x % y); show_f64("f64.mul_add", x, y, x.mul_add(y, 1.5)); show_f64("f64.powi", x, y, x.powi((y as i32) % 40));
}
fn run_f64(n: u32) { let mut r = R(88172645463325252); for i in 0..n { let a = (r.next() >> 12) as f64 / 4503599627370496.0; let b = (r.next() >> 12) as f64 / 4503599627370496.0; match i % 4 { 0 => all_f64(a, b), 1 => all_f64(a * 40.0 - 20.0, b * 10.0), 2 => all_f64(a * 1e6, b * 3.0 - 1.5), _ => { let x = f64::from_bits(r.next()); let y = f64::from_bits(r.next()); all_f64(x, y); } } } for x in [0.0, -0.0, 1.0, -1.0, 0.5, 2.0, f64::INFINITY, f64::NEG_INFINITY, f64::NAN, f64::MIN_POSITIVE, f64::MAX, 0.1, 27.0, 1000.0] { for y in [0.0, -0.0, 1.0, -1.0, 0.5, 2.0, f64::INFINITY, f64::NAN, 3.0] { all_f64(x, y); } } }
fn show_f32(name: &str, x: f32, y: f32, v: f32) { if v.is_nan() { println!("{name} {:x} {:x} NaN", x.to_bits(), y.to_bits()); } else { println!("{name} {:x} {:x} {:x}", x.to_bits(), y.to_bits(), v.to_bits()); } }
fn all_f32(x: f32, y: f32) {
    show_f32("f32.exp", x, y, x.exp());
    show_f32("f32.exp2", x, y, x.exp2());
    show_f32("f32.exp_m1", x, y, x.exp_m1());
    show_f32("f32.ln", x, y, x.ln());
    show_f32("f32.log2", x, y, x.log2());
    show_f32("f32.log10", x, y, x.log10());
    show_f32("f32.ln_1p", x, y, x.ln_1p());
    show_f32("f32.sin", x, y, x.sin());
    show_f32("f32.cos", x, y, x.cos());
    show_f32("f32.tan", x, y, x.tan());
    show_f32("f32.asin", x, y, x.asin());
    show_f32("f32.acos", x, y, x.acos());
    show_f32("f32.atan", x, y, x.atan());
    show_f32("f32.sinh", x, y, x.sinh());
    show_f32("f32.cosh", x, y, x.cosh());
    show_f32("f32.tanh", x, y, x.tanh());
    show_f32("f32.sqrt", x, y, x.sqrt());
    show_f32("f32.cbrt", x, y, x.cbrt());
    show_f32("f32.floor", x, y, x.floor());
    show_f32("f32.ceil", x, y, x.ceil());
    show_f32("f32.round", x, y, x.round());
    show_f32("f32.trunc", x, y, x.trunc());
    show_f32("f32.fract", x, y, x.fract());
    show_f32("f32.recip", x, y, x.recip());
    show_f32("f32.to_degrees", x, y, x.to_degrees());
    show_f32("f32.to_radians", x, y, x.to_radians());
    show_f32("f32.signum", x, y, x.signum());
    show_f32("f32.abs", x, y, x.abs());
    show_f32("f32.powf", x, y, x.powf(y));
    show_f32("f32.atan2", x, y, x.atan2(y));
    show_f32("f32.hypot", x, y, x.hypot(y));
    show_f32("f32.rem_euclid", x, y, x.rem_euclid(y));
    show_f32("f32.div_euclid", x, y, x.div_euclid(y));
    show_f32("f32.copysign", x, y, x.copysign(y));
    show_f32("f32.min", x, y, x.min(y));
    show_f32("f32.max", x, y, x.max(y));
    show_f32("f32.%", x, y, x % y); show_f32("f32.mul_add", x, y, x.mul_add(y, 1.5)); show_f32("f32.powi", x, y, x.powi((y as i32) % 40));
}
fn run_f32(n: u32) { let mut r = R(88172645463325252); for i in 0..n { let a = (r.next() >> 12) as f32 / 4503599627370496.0; let b = (r.next() >> 12) as f32 / 4503599627370496.0; match i % 4 { 0 => all_f32(a, b), 1 => all_f32(a * 40.0 - 20.0, b * 10.0), 2 => all_f32(a * 1e6, b * 3.0 - 1.5), _ => { let x = f32::from_bits(r.next() as u32); let y = f32::from_bits(r.next() as u32); all_f32(x, y); } } } for x in [0.0, -0.0, 1.0, -1.0, 0.5, 2.0, f32::INFINITY, f32::NEG_INFINITY, f32::NAN, f32::MIN_POSITIVE, f32::MAX, 0.1, 27.0, 1000.0] { for y in [0.0, -0.0, 1.0, -1.0, 0.5, 2.0, f32::INFINITY, f32::NAN, 3.0] { all_f32(x, y); } } }
fn main() { let n: u32 = std::env::args().nth(1).unwrap().parse().unwrap(); run_f64(n); run_f32(n); }
