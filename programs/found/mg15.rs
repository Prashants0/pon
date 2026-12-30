// The same with values that have a `drop`.
use std::collections::*;
use std::hash::*;
#[derive(Clone, Default)]
struct B;
struct H(u64);
impl Hasher for H {
    fn finish(&self) -> u64 {
        self.0.wrapping_mul(0x9E3779B97F4A7C15)
    }
    fn write(&mut self, b: &[u8]) {
        for x in b {
            self.0 = self.0 * 31 + *x as u64
        }
    }
}
impl BuildHasher for B {
    type Hasher = H;
    fn build_hasher(&self) -> H {
        H(7)
    }
}
#[derive(Debug)]
struct D(String);
impl Drop for D {
    fn drop(&mut self) {
        println!("d{}", self.0)
    }
}
fn d(s: &str) -> D {
    D(s.into())
}
fn main() {
    let mut m: HashMap<i32, D, B> = HashMap::with_hasher(B);
    for i in 0..20 {
        m.insert(i, d(&i.to_string()));
    }
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        m.retain(|k, _| {
            if *k == 11 {
                panic!("x")
            }
            k % 3 == 0
        })
    }));
    println!("{} {}", r.is_err(), m.len());
    let mut k: Vec<_> = m.keys().copied().collect();
    println!("{k:?}");
    k.sort();
    for i in k {
        assert!(m.contains_key(&i));
        println!("{:?}", m.remove(&i))
    }
    println!("{}", m.len());
}
