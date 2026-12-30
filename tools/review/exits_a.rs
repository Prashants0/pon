// Two ways out of a loop, and one of them calls something before both meet.
#[inline(never)] fn say(n: usize) -> usize { println!("out at {n}"); n * 2 }
#[inline(never)] fn two(a: &[f64; 40], b: &[f64; 40], stop: f64, last: usize) -> (f64, f64, usize) {
    let (mut x, mut y) = (0.0, 0.0); let mut i = 0; let mut k = 0;
    loop {
        if i >= last { break }
        if b[i] > stop { k = say(i); break }
        x += a[i] * 1.5 + b[i]; y += a[i + 1] * 1.5 + b[i + 1]; i += 1;
    }
    (x * 3.0, y * 5.0, k)
}
#[inline(never)] fn four(a: &[f32; 40], b: &[f32; 40], stop: f32, last: usize) -> [f32; 4] {
    let mut s = [0.0f32; 4]; let mut i = 0;
    loop {
        if i >= last { break }
        if b[i] > stop { say(i); break }
        s[0] += a[i] * 1.5 + b[i]; s[1] += a[i + 1] * 1.5 + b[i + 1]; s[2] += a[i + 2] * 1.5 + b[i + 2]; s[3] += a[i + 3] * 1.5 + b[i + 3]; i += 1;
    }
    [s[0] * 3.0, s[1] * 5.0, s[2] * 7.0, s[3] * 9.0]
}
// Both ways out lead to the head of the next loop, which calls something in each turn.
#[inline(never)] fn next(a: &[f64; 40], b: &[f64; 40], stop: f64, last: usize, m: usize) -> f64 {
    let (mut x, mut y) = (0.0, 0.0); let mut i = 0;
    while i < last { if b[i] > stop { break } x += a[i] * 1.5 + b[i]; y += a[i + 1] * 1.5 + b[i + 1]; i += 1; }
    let mut t = 0.0; let mut j = 0;
    while j < m { t = t * 0.5 + say(j) as f64 * x - y; j += 1; }
    t + x - y
}
fn main() {
    let a: [f64; 40] = std::array::from_fn(|i| i as f64 * 1.25 - 7.0); let b: [f64; 40] = std::array::from_fn(|i| (i * 7 % 23) as f64);
    let c: [f32; 40] = std::array::from_fn(|i| a[i] as f32); let d: [f32; 40] = std::array::from_fn(|i| b[i] as f32);
    for stop in [3.0, 15.0, 21.0, 99.0] { for last in [0, 1, 9, 30] {
        println!("{:?} {:?} {:?}", two(&a, &b, stop, last), four(&c, &d, stop as f32, last), next(&a, &b, stop, last, 3));
    } }
}
