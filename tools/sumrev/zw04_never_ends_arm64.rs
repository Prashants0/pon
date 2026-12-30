// zw04 on ARM64: sums e83dbf403, `pon build --release` for ARM64 never ends either, at the same place (`Writer::entries`). A random program, not shortened.
struct P<T> { x: T, y: T, z: T, w: T }
fn bits(x: f64) -> u64 { if x != x { 1 } else { x.to_bits() } }
fn deep(n: usize, x: f64, y: f64) -> f64 { if n == 0 { x - y } else { x * 0.5 + y * deep(n - 1, x + 1.0, y - 0.5) } }
#[inline(never)] fn say(n: usize) -> usize { println!("say {n} {:?}", deep(n % 4 + 1, n as f64, 0.5)); n % 5 }
#[inline(never)] fn poke<T: Copy + Into<f64>>(c: &mut [T], n: usize) -> f32 { let x: f64 = c[n % 11].into(); c[n % 7] = c[n % 13]; if x > 2.0 { 2.0 } else { 0.5 } }
#[inline(never)] fn done(s: &[f64], z: usize, k: i32, u: f64, w: f64) -> u64 { for x in s { print!("{:x} ", bits(*x)); } println!("{z} {k} {:x} {:x}", bits(u), bits(w)); s.iter().fold(z as u64, |h, x| h.wrapping_mul(1099511628211) ^ bits(*x)) }
fn f32s(q: usize) -> Vec<f32> { (0..80).map(|i| { let i = i + q; if q == 4 { [0.0, -0.0, f32::INFINITY, 1.0, f32::MAX, -0.0, f32::MIN_POSITIVE, -3.0, f32::NAN][i * 5 % 9] } else if q == 3 { -0.0 } else { ((i * i * 7 + q * 5) % 41) as f32 * 0.1 - 5.0 } }).collect() }
fn pf32(q: usize) -> Vec<P<f32>> { f32s(q).chunks(4).map(|c| P { x: c[0], y: c[1], z: c[2], w: c[3] }).collect() }
fn f64s(q: usize) -> Vec<f64> { (0..80).map(|i| { let i = i + q; if q == 4 { [0.0, -0.0, f64::INFINITY, 1.0, f64::MAX, -0.0, f64::MIN_POSITIVE, -3.0, f64::NAN][i * 5 % 9] } else if q == 3 { -0.0 } else { ((i * i * 7 + q * 5) % 41) as f64 * 0.1 - 5.0 } }).collect() }
fn pf64(q: usize) -> Vec<P<f64>> { f64s(q).chunks(4).map(|c| P { x: c[0], y: c[1], z: c[2], w: c[3] }).collect() }
#[inline(never)] fn f0(a: &[f64], b: &[f64], c: &mut [f64], p: &[P<f64>], n: usize, t: f64, m: usize) -> u64 {
    let mut s00: f64 = 0.0; let mut s01: f64 = b[1]; let mut s02: f64 = -0.0; let mut z = 1usize; let mut k = 7i32; let mut u = 0.0f32; let mut w = 0.0f32; let mut v: Vec<usize> = vec![];
    let mut i1 = 0; 'l1: while i1 < n { if a[n] != a[n] { break 'l1; } s00 = (s00 + ((a[n + 0] + c[i1 + 0]) + (a[n * 2 % 32 + 0 + 0] - c[i1 + 0]))) * t; s01 = (s01 + ((a[n + 1] + c[i1 + 1]) + (a[n * 2 % 32 + 1 + 0] - c[i1 + 1]))) * t; s02 = (s02 + ((a[n + 2] + c[i1 + 2]) + (a[n * 2 % 32 + 2 + 0] - c[i1 + 2]))) * t; i1 += 1; }
    
    done(&[s00 as f64, s01 as f64, s02 as f64], z ^ v.len(), k, u as f64, w as f64)
}
// f64
#[inline(never)] fn f1(a: &[f64], b: &[f64], c: &mut [f64], p: &[P<f64>], n: usize, t: f64, m: usize) -> u64 {
    let mut s0 = [f64::from(0u8); 4]; let mut s1 = [f64::from(0u8); 4]; let mut z = 1usize; let mut k = 7i32; let mut u = 0.0f32; let mut w = 0.0f32; let mut v: Vec<usize> = vec![];
    'l1: for i1 in (0..5).rev() { s0[0] -= ((t * c[i1 + 0]) * (b[i1 * 2 % 32 + 0 + 1] + b[n * 2 % 32 + 0 + 1])); s0[1] -= ((t * c[i1 + 1]) * (b[i1 * 2 % 32 + 1 + 1] + b[n * 2 % 32 + 1 + 1])); s1[0] -= ((b[i1] - b[i1 + 0 + 1]) - (b[n * 2 % 32 + 0 + 1] - 0.5)); s0[0] -= (b[n + 0] + (-0.0 * (a[i1] - a[i1 + 0 + 1]))); s0[1] -= (b[n + 1] + (-0.0 * (a[i1] - a[i1 + 1 + 1]))); }
    'l2: for i2 in (0..n).rev() { if a[i2] != a[i2] { break; } 'l3: for i3 in (0..n).rev() { if i2 == n / 2 { k ^= i3 as i32; s0[0] += (b[n * 2 % 32 + 0 + 1] + (c[i2 + 0] - 3.0)); s0[1] += (b[n * 2 % 32 + 1 + 1] + (c[i2 + 1] - 3.0)); continue; } s0[0] *= t; s0[1] *= t; let e0 = ((p[i2 % 8].x + p[i3 % 8].x) * b[i2 + 1]); let e1 = ((p[i2 % 8].y + p[i3 % 8].y) * b[i2 + 1]); s0[0] += e0; s0[1] += e1; }  }
    k ^= n as i32; 
    done(&[s0[0] as f64, s0[1] as f64, s1[0] as f64, s1[1] as f64], z ^ v.len(), k, u as f64, w as f64)
}
// f64
#[inline(never)] fn f2(a: &[f64], b: &[f64], c: &mut [f64], p: &[P<f64>], n: usize, t: f64, m: usize) -> u64 {
    let mut s00: f64 = b[1]; let mut s01: f64 = t; let mut z = 1usize; let mut k = 7i32; let mut u = 0.0f32; let mut w = 0.0f32; let mut v: Vec<usize> = vec![];
    'l1: for i1 in (0..n).rev() { u += a[i1] as f32; w += a[i1 + 1] as f32; }
    k ^= n as i32; let mut i2 = 0; 'l2: while i2 < 24 { s00 = (s00 + (a[i2] - a[i2 + 0 + 1])) * t; s01 = (s01 + (a[i2] - a[i2 + 1 + 1])) * t; if n % 3 == 1 { s00 += a[n + 0]; s01 += a[n + 1]; s00 = (s00 + p[n % 8].x) * t; s01 = (s01 + p[n % 8].y) * t; } i2 += 1; }
    'l3: for i3 in 0..n { s00 = (s00 + (t + (t + b[n + 0]))) * t; s01 = (s01 + (t + (t + b[n + 1]))) * t; }
    c[n + 1] = s00 - s01; 
    done(&[s00 as f64, s01 as f64], z ^ v.len(), k, u as f64, w as f64)
}
// f64
#[inline(never)] fn f3(a: &[f64], b: &[f64], c: &mut [f64], p: &[P<f64>], n: usize, t: f64, m: usize) -> u64 {
    let mut s00: f64 = 0.0; let mut s01: f64 = b[1]; let mut s10: f64 = t; let mut s11: f64 = 1.5; let mut s20: f64 = 0.0; let mut s21: f64 = 1.5; let mut s22: f64 = 0.0; let mut s23: f64 = 0.0; let mut z = 1usize; let mut k = 7i32; let mut u = 0.0f32; let mut w = 0.0f32; let mut v: Vec<usize> = vec![];
    let mut i1 = 0; 'l1: loop { if i1 >= n / 2 {  break; } s20 *= ((a[n + 0] + p[n % 8].x) * (a[n + 0] - t)); s21 *= ((a[n + 1] + p[n % 8].y) * (a[n + 0] - t)); s22 *= ((a[n + 2] + p[n % 8].z) * (a[n + 0] - t)); s23 *= ((a[n + 3] + p[n % 8].w) * (a[n + 0] - t)); if a[n] != a[n] { let e0 = ((p[n % 8].x + c[n + 0]) + (a[n + 1] - b[n + 0])); let e1 = ((p[n % 8].y + c[n + 1]) + (a[n + 1] - b[n + 1])); s10 += e0; s11 += e1; s00 = ((p[n % 8].x * (a[i1] - a[i1 + 0 + 1])) * ((b[i1] - b[i1 + 0 + 1]) + c[n + 0])) - s00; s01 = ((p[n % 8].y * (a[i1] - a[i1 + 1 + 1])) * ((b[i1] - b[i1 + 1 + 1]) + c[n + 1])) - s01; s20 *= ((b[i1 + 1] - c[n + 0]) + (a[i1 + 0] - b[n * 2 % 32 + 0 + 2])); s21 *= ((b[i1 + 1] - c[n + 1]) + (a[i1 + 1] - b[n * 2 % 32 + 1 + 2])); s22 *= ((b[i1 + 1] - c[n + 2]) + (a[i1 + 2] - b[n * 2 % 32 + 2 + 2])); s23 *= ((b[i1 + 1] - c[n + 3]) + (a[i1 + 3] - b[n * 2 % 32 + 3 + 2])); } let mut i2 = 0; 'l2: loop { if i2 >= 24 {  break; } if a[i1] < b[i1 + 1] { if i1 == n / 2 { s20 -= a[n + 0]; s21 -= a[n + 1]; s22 -= a[n + 2]; } k = k.wrapping_mul(31).wrapping_add(i2 as i32); k ^= i2 as i32; } if a[i2] < b[i2 + 1] { k ^= n as i32; s10 = (s10 + 3.0) * t; s11 = (s11 + 3.0) * t; break 'l1; } i2 += 1; } s10 += (a[n + 0] * b[i1 + 1]); if b[i1] > t { k ^= i1 as i32;  break 'l1; } s10 = t - s10; s11 = t - s11; i1 += 1; }
    'l3: for (i3, _) in a[..n].iter().enumerate() { if a[i3] != a[i3] { k ^= n as i32; s00 -= ((t * p[i3 % 8].x) - b[i3 + 3]); s01 -= ((t * p[i3 % 8].y) - b[i3 + 3]); continue; } let mut i4 = 0; 'l4: while i4 < 24 { s10 *= -1.25; s11 *= -1.25; s20 += ((a[i4 + 0] * (b[n] - b[n + 0 + 1])) * (b[n + 0] - c[n + 0])); s21 += ((a[i4 + 1] * (b[n] - b[n + 1 + 1])) * (b[n + 1] - c[n + 1])); s22 += ((a[i4 + 2] * (b[n] - b[n + 2 + 1])) * (b[n + 2] - c[n + 2])); s23 += ((a[i4 + 3] * (b[n] - b[n + 3 + 1])) * (b[n + 3] - c[n + 3])); if n == n / 2 { k ^= n as i32; s20 = (s20 + (((a[i3] - a[i3 + 0 + 1]) * c[i4 + 0]) * (c[i3 + 0] * c[i4 + 0]))) * t; s21 = (s21 + (((a[i3] - a[i3 + 1 + 1]) * c[i4 + 1]) * (c[i3 + 1] * c[i4 + 1]))) * t; s22 = (s22 + (((a[i3] - a[i3 + 2 + 1]) * c[i4 + 2]) * (c[i3 + 2] * c[i4 + 2]))) * t; s23 = (s23 + (((a[i3] - a[i3 + 3 + 1]) * c[i4 + 3]) * (c[i3 + 3] * c[i4 + 3]))) * t; continue 'l3; } i4 += 1; }  }
    if s01 > t { k ^= n as i32; } 
    done(&[s00 as f64, s01 as f64, s10 as f64, s11 as f64, s20 as f64, s21 as f64, s22 as f64, s23 as f64], z ^ v.len(), k, u as f64, w as f64)
}
// f64
#[inline(never)] fn f4(a: &[f64], b: &[f64], c: &mut [f64], p: &[P<f64>], n: usize, t: f64, m: usize) -> u64 {
    let mut s00: f64 = b[1]; let mut s01: f64 = t; let mut s02: f64 = -0.0; let mut s03: f64 = 0.0; let mut s10: f64 = 0.0; let mut s11: f64 = 1.5; let mut s12: f64 = t; let mut s13: f64 = 0.0; let mut s20: f64 = t; let mut s21: f64 = 1.5; let mut s22: f64 = t; let mut s23: f64 = -0.0; let mut z = 1usize; let mut k = 7i32; let mut u = 0.0f32; let mut w = 0.0f32; let mut v: Vec<usize> = vec![];
    'l1: for i1 in 0..5 { c[i1 + 0] = b[i1]; }
    let mut i2 = 0; 'l2: loop { if i2 >= 24 { k ^= n as i32; break; } k = k.wrapping_mul(31).wrapping_add(i2 as i32); let mut i3 = 0; 'l3: while i3 < 5 { s20 += ((c[i2 + 0] * b[n + 0]) * ((a[i2] - a[i2 + 0 + 1]) - b[n + 0])); s21 += ((c[i2 + 1] * b[n + 1]) * ((a[i2] - a[i2 + 1 + 1]) - b[n + 1])); s22 += ((c[i2 + 2] * b[n + 2]) * ((a[i2] - a[i2 + 2 + 1]) - b[n + 2])); s23 += ((c[i2 + 3] * b[n + 3]) * ((a[i2] - a[i2 + 3 + 1]) - b[n + 3])); if a[n] < b[n + 1] { if a[i2] != a[i2] { k ^= i3 as i32;  break 'l2; } if a[n] != a[n] { if m & (1 << (n % 16)) != 0 { break; } } } if a[i3] != a[i3] { k ^= i2 as i32; s20 += ((b[n + 0] + (a[i3] - a[i3 + 0 + 1])) + p[n % 8].x); s21 += ((b[n + 1] + (a[i3] - a[i3 + 1 + 1])) + p[n % 8].y); s22 += ((b[n + 2] + (a[i3] - a[i3 + 2 + 1])) + p[n % 8].z); s23 += ((b[n + 3] + (a[i3] - a[i3 + 3 + 1])) + p[n % 8].w); break 'l3; } i3 += 1; }  i2 += 1; }
    if s01 > t { k ^= n as i32; } 'l4: for (i4, _) in a[..n / 2].iter().enumerate() { s10 = (s10 + b[n + 0]) * t; s11 = (s11 + b[n + 1]) * t; s12 = (s12 + b[n + 2]) * t; s13 = (s13 + b[n + 3]) * t; let e0 = (((a[n] - a[n + 0 + 1]) - t) + b[i4 * 2 % 32 + 0 + 0]); let e1 = (((a[n] - a[n + 1 + 1]) - t) + b[i4 * 2 % 32 + 1 + 0]); let e2 = (((a[n] - a[n + 2 + 1]) - t) + b[i4 * 2 % 32 + 2 + 0]); let e3 = (((a[n] - a[n + 3 + 1]) - t) + b[i4 * 2 % 32 + 3 + 0]); s00 += e0; s01 += e1; s02 += e2; s03 += e3; 'l5: for (i5, _) in a[..n / 2].iter().enumerate() { s00 = (-0.0 + a[n * 2 % 32 + 0 + 3]) - s00; s01 = (-0.0 + a[n * 2 % 32 + 1 + 3]) - s01; s02 = (-0.0 + a[n * 2 % 32 + 2 + 3]) - s02; s03 = (-0.0 + a[n * 2 % 32 + 3 + 3]) - s03; u += b[i5] as f32 * 0.1; if i4 % 3 == 1 { return done(&[s00 as f64, s01 as f64, s02 as f64, s03 as f64, s10 as f64, s11 as f64, s12 as f64, s13 as f64, s20 as f64, s21 as f64, s22 as f64, s23 as f64], z, k, u as f64, w as f64); } } let e0 = 0.5; let e1 = 0.5; let e2 = 0.5; let e3 = 0.5; s20 += e0; s21 += e1; s22 += e2; s23 += e3; }
    c[n + 1] = s00 - s01; 
    done(&[s00 as f64, s01 as f64, s02 as f64, s03 as f64, s10 as f64, s11 as f64, s12 as f64, s13 as f64, s20 as f64, s21 as f64, s22 as f64, s23 as f64], z ^ v.len(), k, u as f64, w as f64)
}
// f64
#[inline(never)] fn f5(a: &[f32], b: &[f32], c: &mut [f32], p: &[P<f32>], n: usize, t: f32, m: usize) -> u64 {
    let mut s00: f32 = t; let mut s01: f32 = 0.0; let mut z = 1usize; let mut k = 7i32; let mut u = 0.0f64; let mut w = 0.0f64; let mut v: Vec<usize> = vec![];
    'l1: for (i1, _) in a[..3].iter().enumerate() { s00 *= 3.0; s01 *= 3.0; if a[n] < b[n + 1] { break 'l1; } if s00 > 50.0 { k ^= n as i32;  break; } }
    if s01 > t { k ^= n as i32; } 'l2: for i2 in 0..n { if a[n] != a[n] { return done(&[s00 as f64, s01 as f64], z, k, u as f64, w as f64); } s00 = ((b[i2] - b[i2 + 0 + 1]) * b[i2 + 0]) - s00; s01 = ((b[i2] - b[i2 + 1 + 1]) * b[i2 + 1]) - s01; s00 += ((b[n * 2 % 32 + 0 + 2] * b[n + 0]) + (p[i2 % 8].x * a[i2 + 3])); s01 += ((b[n * 2 % 32 + 1 + 2] * b[n + 0]) + (p[i2 % 8].y * a[i2 + 3])); }
    k ^= n as i32; u += (s00 + s01) as f64; let mut i3 = 0; 'l3: while i3 < n { let e0 = 0.5; let e1 = 0.5; s00 += e0; s01 += e1; let e0 = ((0.5 - b[i3 + 0]) * t); let e1 = ((0.5 - b[i3 + 1]) * t); s00 += e0; s01 += e1; let e0 = ((p[n % 8].x - b[n + 0]) * a[i3 + 0]); s00 += e0; i3 += 1; }
    k ^= n as i32; u += (s00 + s01) as f64; 
    done(&[s00 as f64, s01 as f64], z ^ v.len(), k, u as f64, w as f64)
}
// f32
#[inline(never)] fn f6(a: &[f32], b: &[f32], c: &mut [f32], p: &[P<f32>], n: usize, t: f32, m: usize) -> u64 {
    let mut s0 = [f32::from(0u8); 4]; let mut s10: f32 = 0.0; let mut s11: f32 = 0.0; let mut s12: f32 = -0.0; let mut s20: f32 = -0.0; let mut s21: f32 = -0.0; let mut z = 1usize; let mut k = 7i32; let mut u = 0.0f64; let mut w = 0.0f64; let mut v: Vec<usize> = vec![];
    'l1: for (i1, _) in a[..5].iter().enumerate() { u += b[i1] as f64 * 0.1; 'l2: for i2 in (0..n).rev() { s10 = ((0.5 * (a[i1] - a[i1 + 0 + 1])) * a[n * 2 % 32 + 0 + 3]) - s10; s11 = ((0.5 * (a[i1] - a[i1 + 1 + 1])) * a[n * 2 % 32 + 1 + 3]) - s11; s12 = ((0.5 * (a[i1] - a[i1 + 2 + 1])) * a[n * 2 % 32 + 2 + 3]) - s12; u += b[i2] as f64 * 0.1; } if i1 == n / 2 { break; } s0[0] *= ((b[i1 + 0] - t) * (c[n + 0] - 3.0)); s0[1] *= ((b[i1 + 1] - t) * (c[n + 1] - 3.0)); s0[0] = ((a[n + 0] + t) + ((a[i1] - a[i1 + 0 + 1]) - p[n % 8].x)) - s0[0]; s0[1] = ((a[n + 1] + t) + ((a[i1] - a[i1 + 1 + 1]) - p[n % 8].y)) - s0[1]; }
    if s0[1] > t { k ^= n as i32; } 'l3: for i3 in 0..3 { s20 = (s20 + a[i3 + 0]) * t; s21 = (s21 + a[i3 + 0]) * t; }
    k ^= n as i32; 
    done(&[s0[0] as f64, s0[1] as f64, s10 as f64, s11 as f64, s12 as f64, s20 as f64, s21 as f64], z ^ v.len(), k, u as f64, w as f64)
}
// f32
#[inline(never)] fn f7(a: &[f64], b: &[f64], c: &mut [f64], p: &[P<f64>], n: usize, t: f64, m: usize) -> u64 {
    let mut s00: f64 = 1.5; let mut s01: f64 = t; let mut s02: f64 = 1.5; let mut s03: f64 = 0.0; let mut s10: f64 = b[1]; let mut s11: f64 = 1.5; let mut s2 = [f64::from(0u8); 4]; let mut z = 1usize; let mut k = 7i32; let mut u = 0.0f32; let mut w = 0.0f32; let mut v: Vec<usize> = vec![];
    let mut i1 = 0; 'l1: loop { if i1 >= 5 {  break; } s2[2] *= t; s2[0] *= t; s2[1] *= t; s2[3] *= t; s2[1] -= ((a[i1 + 1] - b[i1 + 0]) - (b[n] - b[n + 1 + 1])); s2[2] -= ((a[i1 + 2] - b[i1 + 0]) - (b[n] - b[n + 2 + 1])); s2[0] -= ((a[i1 + 0] - b[i1 + 0]) - (b[n] - b[n + 0 + 1])); s2[3] -= ((a[i1 + 3] - b[i1 + 0]) - (b[n] - b[n + 3 + 1])); s2[0] += (t + (3.0 * t)); s2[1] += (t + (3.0 * t)); s2[2] += (t + (3.0 * t)); s2[3] += (t + (3.0 * t)); i1 += 1; }
    c[n + 1] = s00 - s01; 'l2: for (i2, _) in a[..3].iter().enumerate() { s00 -= (t * a[i2 * 2 % 32 + 0 + 2]); s01 -= (t * a[i2 * 2 % 32 + 1 + 2]); s02 -= (t * a[i2 * 2 % 32 + 2 + 2]); s03 -= (t * a[i2 * 2 % 32 + 3 + 2]); s00 = ((3.0 - a[i2 + 0]) * b[i2 + 0]) - s00; s01 = ((3.0 - a[i2 + 1]) * b[i2 + 1]) - s01; s02 = ((3.0 - a[i2 + 2]) * b[i2 + 2]) - s02; s03 = ((3.0 - a[i2 + 3]) * b[i2 + 3]) - s03; }
    
    done(&[s00 as f64, s01 as f64, s02 as f64, s03 as f64, s10 as f64, s11 as f64, s2[0] as f64, s2[1] as f64, s2[2] as f64, s2[3] as f64], z ^ v.len(), k, u as f64, w as f64)
}
// f64
#[inline(never)] fn f8(a: &[f32], b: &[f32], c: &mut [f32], p: &[P<f32>], n: usize, t: f32, m: usize) -> u64 {
    let mut s0 = [f32::from(0u8); 4]; let mut s10: f32 = 1.5; let mut s11: f32 = 0.0; let mut s12: f32 = -0.0; let mut s13: f32 = b[1]; let mut z = 1usize; let mut k = 7i32; let mut u = 0.0f64; let mut w = 0.0f64; let mut v: Vec<usize> = vec![];
    'l1: for i1 in 0..3 { s10 += -0.0; s11 += -0.0; s12 += -0.0; s13 += -0.0; }
    if s0[1] > t { k ^= n as i32; } 'l2: for i2 in 0..5 { s10 *= ((-0.0 + -1.25) + (b[i2 * 2 % 32 + 0 + 0] + p[n % 8].x)); s11 *= ((-0.0 + -1.25) + (b[i2 * 2 % 32 + 1 + 0] + p[n % 8].y)); s12 *= ((-0.0 + -1.25) + (b[i2 * 2 % 32 + 2 + 0] + p[n % 8].z)); }
    c[n + 1] = s0[0] - s0[1]; 'l3: for i3 in (0..n).rev() { if b[n] > t { if m & (1 << (n % 16)) != 0 { k ^= i3 as i32;  break 'l3; } } else { c[i3 + 2] = b[i3]; } s10 += t; s11 += t; s12 += t; s13 += t; s10 += ((t + b[i3 + 0]) * (t + b[n + 0])); s11 += ((t + b[i3 + 1]) * (t + b[n + 1])); s12 += ((t + b[i3 + 2]) * (t + b[n + 2])); s13 += ((t + b[i3 + 3]) * (t + b[n + 3])); 'l4: for (i4, _) in a[..5].iter().enumerate() { s10 -= ((a[i3 * 2 % 32 + 0 + 0] * -1.25) + (b[i4 + 0] - c[i4 + 0])); s11 -= ((a[i3 * 2 % 32 + 1 + 0] * -1.25) + (b[i4 + 1] - c[i4 + 1])); s12 -= ((a[i3 * 2 % 32 + 2 + 0] * -1.25) + (b[i4 + 2] - c[i4 + 2])); s13 -= ((a[i3 * 2 % 32 + 3 + 0] * -1.25) + (b[i4 + 3] - c[i4 + 3])); s0[0] += (p[n % 8].x * (a[i4 + 2] * -0.0)); s0[1] += (p[n % 8].y * (a[i4 + 2] * -0.0)); s0[2] += (p[n % 8].z * (a[i4 + 2] * -0.0)); s0[3] += (p[n % 8].w * (a[i4 + 2] * -0.0)); } if m & (1 << (n % 16)) != 0 { return done(&[s0[0] as f64, s0[1] as f64, s0[2] as f64, s0[3] as f64, s10 as f64, s11 as f64, s12 as f64, s13 as f64], z, k, u as f64, w as f64); } s0[1] *= ((a[n + 2] - p[i3 % 8].y) + (p[n % 8].y - p[n % 8].y)); s0[0] *= ((a[n + 2] - p[i3 % 8].x) + (p[n % 8].x - p[n % 8].x)); s0[2] *= ((a[n + 2] - p[i3 % 8].z) + (p[n % 8].z - p[n % 8].z)); s0[3] *= ((a[n + 2] - p[i3 % 8].w) + (p[n % 8].w - p[n % 8].w)); if m & (1 << (n % 16)) != 0 { k ^= i3 as i32;  break 'l3; } }
    k ^= n as i32; 
    done(&[s0[0] as f64, s0[1] as f64, s0[2] as f64, s0[3] as f64, s10 as f64, s11 as f64, s12 as f64, s13 as f64], z ^ v.len(), k, u as f64, w as f64)
}
// f32
fn main() {
    for q in 0..5 {
        for (n, t, m) in [(0, 1.0, 0), (1, 5.0, 3), (7, 11.0, 0x5555), (24, 3.0, 0x0f30), (23, 99.0, 0)] { let mut c = f64s(q + 2); let h = f0(&f64s(q), &f64s(q + 1), &mut c, &pf64(q), n, t, m); println!("f0 {q} {n} {h:x} {:x}", c.iter().fold(0u64, |h, &x| h.wrapping_mul(31).wrapping_add(bits(x as f64)))); }
        for (n, t, m) in [(0, 1.0, 0), (1, 5.0, 3), (7, 11.0, 0x5555), (24, 3.0, 0x0f30), (23, 99.0, 0)] { let mut c = f64s(q + 2); let h = f1(&f64s(q), &f64s(q + 1), &mut c, &pf64(q), n, t, m); println!("f1 {q} {n} {h:x} {:x}", c.iter().fold(0u64, |h, &x| h.wrapping_mul(31).wrapping_add(bits(x as f64)))); }
        for (n, t, m) in [(0, 1.0, 0), (1, 5.0, 3), (7, 11.0, 0x5555), (24, 3.0, 0x0f30), (23, 99.0, 0)] { let mut c = f64s(q + 2); let h = f2(&f64s(q), &f64s(q + 1), &mut c, &pf64(q), n, t, m); println!("f2 {q} {n} {h:x} {:x}", c.iter().fold(0u64, |h, &x| h.wrapping_mul(31).wrapping_add(bits(x as f64)))); }
        for (n, t, m) in [(0, 1.0, 0), (1, 5.0, 3), (7, 11.0, 0x5555), (24, 3.0, 0x0f30), (23, 99.0, 0)] { let mut c = f64s(q + 2); let h = f3(&f64s(q), &f64s(q + 1), &mut c, &pf64(q), n, t, m); println!("f3 {q} {n} {h:x} {:x}", c.iter().fold(0u64, |h, &x| h.wrapping_mul(31).wrapping_add(bits(x as f64)))); }
        for (n, t, m) in [(0, 1.0, 0), (1, 5.0, 3), (7, 11.0, 0x5555), (24, 3.0, 0x0f30), (23, 99.0, 0)] { let mut c = f64s(q + 2); let h = f4(&f64s(q), &f64s(q + 1), &mut c, &pf64(q), n, t, m); println!("f4 {q} {n} {h:x} {:x}", c.iter().fold(0u64, |h, &x| h.wrapping_mul(31).wrapping_add(bits(x as f64)))); }
        for (n, t, m) in [(0, 1.0, 0), (1, 5.0, 3), (7, 11.0, 0x5555), (24, 3.0, 0x0f30), (23, 99.0, 0)] { let mut c = f32s(q + 2); let h = f5(&f32s(q), &f32s(q + 1), &mut c, &pf32(q), n, t, m); println!("f5 {q} {n} {h:x} {:x}", c.iter().fold(0u64, |h, &x| h.wrapping_mul(31).wrapping_add(bits(x as f64)))); }
        for (n, t, m) in [(0, 1.0, 0), (1, 5.0, 3), (7, 11.0, 0x5555), (24, 3.0, 0x0f30), (23, 99.0, 0)] { let mut c = f32s(q + 2); let h = f6(&f32s(q), &f32s(q + 1), &mut c, &pf32(q), n, t, m); println!("f6 {q} {n} {h:x} {:x}", c.iter().fold(0u64, |h, &x| h.wrapping_mul(31).wrapping_add(bits(x as f64)))); }
        for (n, t, m) in [(0, 1.0, 0), (1, 5.0, 3), (7, 11.0, 0x5555), (24, 3.0, 0x0f30), (23, 99.0, 0)] { let mut c = f64s(q + 2); let h = f7(&f64s(q), &f64s(q + 1), &mut c, &pf64(q), n, t, m); println!("f7 {q} {n} {h:x} {:x}", c.iter().fold(0u64, |h, &x| h.wrapping_mul(31).wrapping_add(bits(x as f64)))); }
        for (n, t, m) in [(0, 1.0, 0), (1, 5.0, 3), (7, 11.0, 0x5555), (24, 3.0, 0x0f30), (23, 99.0, 0)] { let mut c = f32s(q + 2); let h = f8(&f32s(q), &f32s(q + 1), &mut c, &pf32(q), n, t, m); println!("f8 {q} {n} {h:x} {:x}", c.iter().fold(0u64, |h, &x| h.wrapping_mul(31).wrapping_add(bits(x as f64)))); }
    }
}
