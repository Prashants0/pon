// The bits of a decimal are asked for as a number only on some ways: in the others they are not carried along, and nothing changes.
#[derive(Clone, Copy, Debug, PartialEq)] enum V { I(i64), F(f64), N }
fn bits(v: V) -> u64 { match v { V::I(x) => x as u64, V::F(x) => x.to_bits(), V::N => 7 } }
fn add(a: V, b: V) -> V {
    match (a, b) { (V::I(x), V::I(y)) => V::I(x.wrapping_add(y)), (V::F(x), V::F(y)) => V::F(x + y), (V::I(x), V::F(y)) | (V::F(y), V::I(x)) => V::F(x as f64 + y), _ => V::N }
}
#[inline(never)] fn sum(v: &[V], n: usize) -> V { let mut s = V::F(0.0); for i in 0..n { s = add(s, v[i % v.len()]); s = match s { V::F(x) if x > 1e3 => V::F(x * 0.5), V::N => V::I(0), s => s }; } s }
#[inline(never)] fn turned(n: u64) -> u64 { let mut s = V::I(n as i64); let mut h = 0u64; for i in 0..n { s = match s { V::I(x) if x & 1 == 0 => V::F(x as f64 * 0.75), V::I(x) => V::I(x * 3 + 1), V::F(x) => V::I(x.to_bits() as i64 >> (40 + i % 9)), V::N => V::N }; h = h.rotate_left(5) ^ bits(s); } h }
#[inline(never)] fn left(n: u64) -> (V, V) { let mut a = V::F(-0.0); let mut b = V::I(i64::MIN); for i in 0..n { if i == 5 { break } let c = a; a = b; b = if let V::F(x) = c { V::F(x - 1.5) } else { c }; } (a, b) }
#[inline(never)] fn odd(n: u64) -> u64 { let mut s = V::F(f64::NAN); for i in 0..n { if i % 3 == 2 { s = V::F(f64::from_bits(bits(s) ^ i)); } else if i % 7 == 6 { s = V::N; } } bits(s) }
fn main() {
    let v = [V::F(0.5), V::I(3), V::F(-0.0), V::I(-40), V::F(1e2), V::N, V::F(0.1)];
    for n in [0, 1, 2, 5, 6, 7, 40, 1000] { println!("{:?} {:?} {} {:?} {}", sum(&v[..5], n), sum(&v, n), turned(n as u64), left(n as u64), odd(n as u64)); }
}
