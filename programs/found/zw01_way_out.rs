// zw01: sums e83dbf403, ARM64 --release. Expected (rustc, a7f6cbb81, x86-64): "stop 17.0" and "(10.0, 14.0)". Got (10.0, 0.0).
// The vector of x and y stays in v8 over the call on one of the two ways out; only its lower 8 bytes survive that.
// `write` in sums.rs takes the lanes out in the first block that needs them, behind the call.
// Keeps `x` over the call it makes, in d8.
fn depth(n: usize, x: f64) -> f64 { if n == 0 { x } else { x * 0.5 + depth(n - 1, x + 1.0) } }
fn sums(a: &[f64; 40], stop: f64, last: usize) -> (f64, f64) {
    let (mut x, mut y) = (0.0, 0.0);
    let mut i = 0;
    loop {
        x += a[i];
        y += a[i + 1];
        i += 1;
        if i >= last { break }
        if a[i] > stop {
            println!("stop {:?}", depth(3, a[i]));
            break;
        }
    }
    (x, y)
}
fn main() {
    let a: [f64; 40] = std::array::from_fn(|i| i as f64 + 1.0);
    println!("{:?}", sums(&a, 4.0, 30));
}
