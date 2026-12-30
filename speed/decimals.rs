#[derive(Clone, Copy, Debug, PartialEq)]
enum V { I(i64), F(f64), B(bool), N }
#[inline(never)] fn bits(x: f64) -> u64 { x.to_bits() }
#[inline(never)] fn from(x: u64) -> f64 { f64::from_bits(x) }
#[inline(never)] fn hash(v: &[f64]) -> u64 { let mut h = 7u64; for x in v { h = (h ^ x.to_bits()).wrapping_mul(0x100000001b3); } h }
#[inline(never)] fn add(a: V, b: V) -> V { match (a, b) { (V::I(x), V::I(y)) => V::I(x.wrapping_add(y)), (V::F(x), V::F(y)) => V::F(x + y), (V::I(x), V::F(y)) | (V::F(y), V::I(x)) => V::F(x as f64 + y), _ => V::N } }
#[inline(never)] fn run(v: &[V], n: usize) -> V { let mut s = V::F(0.0); for i in 0..n { s = add(s, v[i % v.len()]); s = match s { V::F(x) if x > 1e9 => V::F(x * 0.5), V::N => V::I(0), s => s }; } s }
#[inline(never)] fn put(v: &mut Vec<V>, n: usize) { let mut acc = V::I(1); for i in 0..n { let k = i % v.len(); let old = v[k]; acc = match (acc, old) { (V::I(a), V::I(b)) => V::I(a ^ b), (V::I(a), V::F(b)) => V::F(b + a as f64 * 1e-3), (V::F(a), V::F(b)) => V::F(a * 0.25 + b), (V::F(a), V::I(b)) => V::I(b.wrapping_add(a as i64)), (a, _) => a }; v[k] = acc; } }
fn main() {
    let n: usize = std::env::args().nth(1).map_or(40_000_000, |a| a.parse().unwrap());
    let v: Vec<V> = (0..64).map(|i| match i % 5 { 0 | 1 => V::F(i as f64 * 0.5), 2 | 3 => V::I(i), _ => V::B(i % 2 == 0) }).collect();
    let f: Vec<f64> = (0..1000).map(|i| i as f64 / 7.0).collect();
    let t = std::time::Instant::now(); let mut h = 0; for _ in 0..n / 1000 { h ^= hash(&f); } eprintln!("hash {:?}", t.elapsed());
    let t = std::time::Instant::now(); let r = run(&v, n); eprintln!("run {:?}", t.elapsed());
    let mut w = v.clone(); let t = std::time::Instant::now(); put(&mut w, n); eprintln!("put {:?}", t.elapsed());
    println!("{h} {r:?} {:?} {} {}", w[3], bits(1.5), from(77 << 52));
}
