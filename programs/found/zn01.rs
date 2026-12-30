// Tiny floats whose bits are 2, 4 or 8 are not the factors of an address (x86-64 with --release).
fn step(r: f64, n: u32) -> f64 { if n == 0 { r } else { step(r * 1e-323 + 11.0, n - 1) } }
fn main() {
    let mut r = 255.0f64;
    let mut s = 1.0f64;
    let mut t = 3.0f64;
    for i in 0..5u32 {
        r = r * 1e-323 + 11.0;
        s = 7.0 + 2e-323 * s;
        t = t * 4e-323 + s;
        println!("{} {} {} {}", r, s, t, i);
    }
    println!("{}", step(255.0, 3));
}
