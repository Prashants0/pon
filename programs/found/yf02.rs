// Values next to 128-bit operations whose type is only inferred later (yf01); three of these lines were wrong in debug builds.
use std::ops::{Add, Mul, Shl, Sub};
fn g(a: u64, b: u128, c: u64) -> u128 { a as u128 + b + c as u128 }
fn poly<T: Copy + Add<Output = T> + Mul<Output = T>>(a: u64, x: T, y: T, f: fn(u64, T, u64) -> u64) -> u64 { let b = 3; f(a * 2, x * y + x, a + b) }
fn pick(a: u64, x: u128, b: u64) -> u64 { a.wrapping_mul(31).wrapping_add((x >> 3) as u64).wrapping_mul(7).wrapping_add(b) }
fn pick2(a: u64, x: i128, b: u64) -> u64 { a.wrapping_mul(31).wrapping_add((x >> 3) as u64).wrapping_mul(7).wrapping_add(b) }
fn sh<T: Shl<u32, Output = T> + Sub<Output = T> + Copy>(x: T, n: u32, a: [u64; 2]) -> (u64, T, u64) { (a[0] + 1, (x << n) - x, a[1] + a[0]) }
struct P { a: u64, w: u128, b: u64 }
fn swap<A, B>(a: A, b: B) -> (B, A) { (b, a) }
fn main() {
    let z: u64 = std::env::args().count() as u64 * 7;
    println!("{}", poly(z, 1u128 << 70, 3, pick));
    println!("{}", poly(z, -(1i128 << 70), 3, pick2));
    println!("{:?} {:?}", sh(5u128, 66, [z, z + 1]), sh(5i128, 99, [z, 2]));
    let k = 9; let p = P { a: z + 1, w: (k << 77) / 3 + k % 4, b: z * z }; println!("{} {} {}", p.a, p.w, p.b);
    let q = 1; let (b, a) = swap(z + 2, q << 90); println!("{} {}", a, g(z * 5, b, z + 3));
    let mut acc = 0; for i in 0..5 { acc = acc * 1_000_000 + i; } println!("{}", g(z * 3, acc, z * 4));
    let m = [z * 2, z * 3]; let i = 1; let s = 4; println!("{}", m[i] as u128 + g(m[0] - 1, (s << 80) - s, m[i] + 1));
    let f = |x: u128, y: u64| g(y + 1, x * 7, y * 2); println!("{}", f(1 << 100, z));
    let t = Some(3); let r = match t { Some(v) if v * 2 > 5 => g(z * 2, v << 64, z), Some(v) => v, None => 0 }; println!("{r}");
    let v: Vec<(u64, u128)> = (0..3).map(|i| (i * z, (1 + i as u128) << 65)).collect(); println!("{:?}", v);
    let n = 5; let c = n * 3 > n << 2; println!("{} {}", c as u64 + z * 2, g(1, n, 1));
    let mut w = 1; w <<= 70; w -= 1; w ^= 5; println!("{}", z * 3 + g(z * 2, w, 1) as u64);
}
