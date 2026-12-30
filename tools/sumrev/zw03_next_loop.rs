// zw03: sums e83dbf403, ARM64 --release. Expected "47.28125 7736.375". Got "54.78125 8478.875".
// Two ways out lead to the head of the next loop. The lanes are taken out in that head, so the vector stays in use over the calls of that loop.
// Keeps `x` over the call it makes, in d8.
fn depth(n: usize, x: f64) -> f64 { if n == 0 { x } else { x * 0.5 + depth(n - 1, x + 1.0) } }
// Both ways out of the first loop lead to the head of the second one, which calls something in each turn.
fn next(a: &[f64; 40], stop: f64, last: usize, m: usize) -> f64 {
    let (mut x, mut y, mut z) = (0.0, 0.0, 1.0);
    let mut i = 0;
    let mut t;
    loop {
        x += a[i];
        y += a[i + 1];
        i += 1;
        if i >= last { t = 1.0; break }
        z = z * 0.5 + a[i];
        if z > stop { t = z; break }
    }
    let mut j = 0;
    loop { t = t * 0.5 + depth(3, a[j]) * x - y; j += 1; if j >= m { break } }
    t
}
fn main() {
    let a: [f64; 40] = std::array::from_fn(|i| i as f64 + 1.0);
    println!("{:?} {:?}", next(&a, 4.0, 30, 3), next(&a, 400.0, 30, 3));
}
