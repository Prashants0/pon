// Both ways out come after the additions of the turn, so the same sums are needed behind both, and one of them calls something first.
#[inline(never)] fn say(n: usize) -> usize { println!("out at {n}"); n * 2 }
#[inline(never)] fn two(a: &[f64; 40], b: &[f64; 40], stop: f64, last: usize) -> (f64, f64) {
    let (mut x, mut y) = (0.0, 0.0); let mut i = 0;
    loop { x += a[i] * 1.5 + b[i]; y += a[i + 1] * 1.5 + b[i + 1]; i += 1; if i >= last { break } if b[i] > stop { say(i); break } }
    (x * 3.0, y * 5.0)
}
#[inline(never)] fn four(a: &[f32; 40], b: &[f32; 40], stop: f32, last: usize) -> [f32; 4] {
    let mut s = [0.0f32; 4]; let mut i = 0;
    loop { s[0] += a[i] * 1.5 + b[i]; s[1] += a[i + 1] * 1.5 + b[i + 1]; s[2] += a[i + 2] * 1.5 + b[i + 2]; s[3] += a[i + 3] * 1.5 + b[i + 3]; i += 1; if i >= last { break } if b[i] > stop { say(i); break } }
    [s[0] * 3.0, s[1] * 5.0, s[2] * 7.0, s[3] * 9.0]
}
#[inline(never)] fn count(a: &[f64; 40], b: &[f64; 40], stop: f64, last: usize) -> (f64, f64, usize) {
    let (mut x, mut y) = (0.0, 0.0); let mut i = 0; let mut k = 1;
    loop { x += a[i] * 1.5 + b[i]; y += a[i + 1] * 1.5 + b[i + 1]; i += 1; if i >= last { break } if b[i] > stop { k = say(i); if k > 9 { k += say(k); } break } }
    (x * 3.0, y * 5.0, k)
}
#[inline(never)] fn next(a: &[f64; 40], b: &[f64; 40], stop: f64, last: usize, m: usize) -> f64 {
    let (mut x, mut y) = (0.0, 0.0); let mut i = 0;
    loop { x += a[i] * 1.5 + b[i]; y += a[i + 1] * 1.5 + b[i + 1]; i += 1; if i >= last { break } if b[i] > stop { break } }
    let mut t = 0.0; let mut j = 0;
    loop { t = t * 0.5 + say(j) as f64 * x - y; j += 1; if j >= m { break } }
    t + x - y
}
fn main() {
    let a: [f64; 40] = std::array::from_fn(|i| i as f64 * 1.25 - 7.0); let b: [f64; 40] = std::array::from_fn(|i| (i * 7 % 23) as f64);
    let c: [f32; 40] = std::array::from_fn(|i| a[i] as f32); let d: [f32; 40] = std::array::from_fn(|i| b[i] as f32);
    for stop in [3.0, 15.0, 21.0, 99.0] { for last in [1, 2, 9, 30] {
        println!("{:?} {:?} {:?} {:?}", two(&a, &b, stop, last), four(&c, &d, stop as f32, last), count(&a, &b, stop, last), next(&a, &b, stop, last, 3));
    } }
}
