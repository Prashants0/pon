// zw05: no fault. Right with e83dbf403, but it needs the check "meet" (`all.retain` in `tracks` of sums.rs):
// without it the pass uses a value that is gone. As a body for tests/pairs.rs see zw05_meet_test.txt.
// `x + y` is computed in the loop and only needed behind it: it belongs to both sums.
fn sums(a: &[f64; 40], stop: f64) -> (f64, f64) {
    let (mut x, mut y) = (0.0, 0.0);
    let mut i = 0;
    loop {
        x += a[i];
        y += a[i + 1];
        i += 1;
        let s = x + y;
        if i >= 30 { return (s, 1.0) }
        x *= 0.5;
        y *= 0.5;
        if a[i] > stop { return (s, 2.0) }
    }
}
fn main() {
    let a: [f64; 40] = std::array::from_fn(|i| i as f64 + 1.0);
    println!("{:?} {:?}", sums(&a, 9.0), sums(&a, 99.0));
}
