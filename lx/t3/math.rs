fn c32(x: f32) -> u64 { if x.is_nan() { 7 } else { x.to_bits() as u64 } }
fn c64(x: f64) -> u64 { if x.is_nan() { 7 } else { x.to_bits() } }
fn hx(h: &[u64]) -> String { let mut s = String::new(); for x in h { s.push_str(&format!("{x:x} ")); } s }
fn mix(h: u64, x: u64) -> u64 { (h ^ x).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29) }
struct R(u64);
impl R { fn next(&mut self) -> u64 { self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15); let mut z = self.0; z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9); z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb); z ^ (z >> 31) } }
fn main() {
    let a: Vec<String> = std::env::args().collect(); let part: u64 = a[2].parse().unwrap();
    match a[1].as_str() {
        "f32" => { // an eighth of all numbers
            let lo = part << 29; for b in 0..16u64 { let mut h = [0u64; 4]; let mut i = lo + (b << 25); let e = i + (1 << 25);
                while i < e { let x = f32::from_bits(i as u32); h[0] = mix(h[0], c32(x.exp())); h[1] = mix(h[1], c32(x.exp2())); h[2] = mix(h[2], c32(x.ln())); h[3] = mix(h[3], c32(x.log2())); i += 1; }
                println!("f32 {part}.{b} {}", hx(&h)); } }
        "f64" => { let mut r = R(part); for b in 0..16 { let mut h = [0u64; 5]; for k in 0..1_500_000u64 { let q = r.next(); let x = if k % 3 == 0 { f64::from_bits(q) } else if k % 3 == 1 { (q as i64 as f64) * 2f64.powi(-53) } else { 1.0 + (q as i64 as f64) * 2f64.powi(-70) };
                let y = if k % 2 == 0 { (r.next() as i64 as f64) * 2f64.powi(-56) } else { f64::from_bits(r.next()) };
                h[0] = mix(h[0], c64(x.exp())); h[1] = mix(h[1], c64(x.exp2())); h[2] = mix(h[2], c64(x.ln())); h[3] = mix(h[3], c64(x.log2())); h[4] = mix(h[4], c64(x.powf(y))); h[4] = mix(h[4], c32((x as f32).powf(y as f32))); }
                println!("f64 {part}.{b} {}", hx(&h)); } }
        "edge" => { let mut v: Vec<f64> = vec![0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 0.1, 1e-3, 1e3, 1e10, 1e16, 9007199254740991.0, 9007199254740993.0, 4503599627370497.5, 16777215.0, 16777217.0, 8388607.5, 1e30, 1e300, 1e-300, 1e-30, f64::MAX, f64::MIN_POSITIVE, f64::from_bits(1), f64::INFINITY, f64::NAN, f64::EPSILON, 1.0 + f64::EPSILON, 1.0 - f64::EPSILON,
                 709.0, 709.782712893384, 709.7827128933841, 745.1332191019411, 745.1332191019412, 708.4, 744.0, 1023.0, 1024.0, 1023.9999999999999, 1074.0, 1074.9999, 1075.0, 1076.0, 1022.0, 1022.5, 88.72283, 88.72284, 88.8, 87.3, 103.27, 103.28, 103.97207, 103.98, 104.0, 127.0, 128.0, 126.5, 149.0, 149.5, 150.0, 151.0, f32::MAX as f64, f32::MIN_POSITIVE as f64, f32::from_bits(1) as f64, f32::EPSILON as f64];
            let n = v.len(); for i in 0..n { let x = v[i]; v.push(-x); }
            for &x in &v { let s = x as f32; println!("{x:?}: {:x} {:x} {:x} {:x} | {:x} {:x} {:x} {:x}", c64(x.exp()), c64(x.exp2()), c64(x.ln()), c64(x.log2()), c32(s.exp()), c32(s.exp2()), c32(s.ln()), c32(s.log2()));
                for &y in &v { println!("  {x:?} ^ {y:?} = {:x} {:x} {:?}", c64(x.powf(y)), c32(s.powf(y as f32)), x.powf(y)); } } }
        _ => { let n = 20_000_000u64; let t = std::time::Instant::now(); let mut s = 0.0f64; let mut f = 0.0f32;
            match part { 0 => for i in 0..n { s += (i as f64 * 1e-6).exp(); }, 1 => for i in 1..n { s += (i as f64).ln(); }, 2 => for i in 1..n { s += (i as f64).powf(1.3); }, 3 => for i in 1..n { s += (i as f64 * 1e-6).exp2(); }, 4 => for i in 0..n { f += (i as f32 * 1e-6).exp(); }, 5 => for i in 1..n { f += (i as f32).ln(); }, _ => for i in 1..n { f += (i as f32).powf(1.3); } }
            eprintln!("{:.2}", t.elapsed().as_nanos() as f64 / n as f64); println!("{s:?} {f:?}"); }
    }
}
