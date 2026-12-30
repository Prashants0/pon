// Two sums are taken out of their vector behind the loop, then something is called, and only then they are added.
#[inline(never)] fn say(n: usize) -> usize { println!("say {n}"); n * 2 }
#[inline(never)] fn two(a: &[f64; 40], n: usize) -> f64 { let (mut x, mut y) = (0.0, 0.0); for i in 0..n { x += a[i] * 1.5 + b[i]; y += a[i + 1] * 1.5 + b[i + 1]; } say(n); x + y }
#[inline(never)] fn small(a: &[f32; 40], n: usize) -> f32 { let (mut x, mut y) = (0.0, 0.0); for i in 0..n { x += a[i] * 1.5 + b[i]; y += a[i + 1] * 1.5 + b[i + 1]; } let k = say(n); if k > 2 { println!("more"); } x + y }
#[inline(never)] fn four(a: &[f32; 40], n: usize) -> f32 { let mut s = [0.0f32; 4]; for i in 0..n { s[0] += a[i] * 1.5 + b[i]; s[1] += a[i + 1] * 1.5 + b[i + 1]; s[2] += a[i + 2] * 1.5 + b[i + 2]; s[3] += a[i + 3] * 1.5 + b[i + 3]; } say(n); (s[0] + s[1]) * (s[2] + s[3]) }
#[inline(never)] fn turns(a: &[f64; 40], n: usize) -> f64 { let mut t = 0.0; for k in 0..3 { let (mut x, mut y) = (0.0, 0.0); for i in k..n { x += a[i] * 1.5 + b[i]; y += a[i + 1] * 1.5 + b[i + 1]; } say(k); t += x + y; } t }
fn main() {
    let a: [f64; 40] = std::array::from_fn(|i| i as f64 * 1.25 - 7.0); let c: [f32; 40] = std::array::from_fn(|i| a[i] as f32);
    for n in [0, 1, 2, 9, 30] { println!("{} {} {} {}", two(&a, n), small(&c, n), four(&c, n), turns(&a, n)); }
}
