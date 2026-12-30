// zw02: sums e83dbf403, ARM64 --release. Expected 99.0 and 13365.0 (last lines). Got 45.0: one of the two sums is lost.
// The lanes are taken out before the call, but isel.rs (`halves`, FADDP) adds them from the vector itself behind the call.
// n >= 1 and one shape of loop only, so that the halves are taken out of the vector right behind the loop
fn sum(a: &[f64; 40], n: usize) -> f64 {
    let (mut x, mut y) = (0.0, 0.0);
    let mut i = 0;
    loop { x += a[i]; y += a[i + 1]; i += 1; if i >= n { break } }
    println!("first {:?}", (a[n], a[0]));
    x + y
}
fn small(a: &[f32; 40], n: usize) -> f32 {
    let mut s = [0.0f32; 4];
    let mut i = 0;
    loop { s[0] += a[i]; s[1] += a[i + 1]; s[2] += a[i + 2]; s[3] += a[i + 3]; i += 1; if i >= n { break } }
    println!("first {:?}", (a[n], a[0]));
    (s[0] + s[1]) * (s[2] + s[3])
}
fn main() {
    let a: [f64; 40] = std::array::from_fn(|i| i as f64 + 1.0);
    let b: [f32; 40] = std::array::from_fn(|i| i as f32 + 1.0);
    println!("{:?}", sum(&a, 9));
    println!("{:?}", small(&b, 9));
}
