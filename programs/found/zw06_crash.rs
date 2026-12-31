// tovi build --release: internal compiler error, index 4294967295 (crates/tovi_emit/src/isel.rs:373, x64/isel.rs:377)
fn run(p: f64, q: f64, n: usize) -> f64 {
    let (mut a, mut b, mut c, mut d) = (p * 2.0, p * 3.0, p * 4.0, p * 5.0);
    for _ in 0..n {
        (a, b, c, d) = (q + c + 0.0, q + d + 1.0, q + d, p + b + 3.0);
        (a, b, c, d) = (q + a, q + d + 1.0, p + a, q + c);
    }
    a * 1.0 + b * 2.0 + c * 3.0 + d * 4.0
}
fn main() { let n = std::env::args().count(); println!("{} {}", run(n as f64, 0.5, 3), run(2.0, 0.25, n)); }
