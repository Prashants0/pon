// Results that go back into what the call reads: r = r.mul(&b).
#[derive(Clone, Copy, Debug, PartialEq)]
struct M<const N: usize> { a: [u64; N] }
impl<const N: usize> M<N> {
    fn new(k: u64) -> Self { let mut a = [0; N]; for i in 0..N { a[i] = k.wrapping_mul(i as u64 * 7 + 3) ^ (k >> 3); } M { a } }
    #[inline(never)]
    fn mul(&self, o: &Self) -> Self {
        let mut r = M { a: [0; N] };
        for i in 0..N { r.a[i] = self.a[i].wrapping_mul(o.a[N - 1 - i]) ^ self.a[(i + 1) % N] ^ o.a[0]; }
        if std::ptr::eq(self, o) { r.a[0] ^= 1 << 40; }
        r
    }
    #[inline(never)]
    fn checked(&self, o: &Self, most: u64) -> Option<Self> {
        let mut r = M { a: [0; N] };
        for i in 0..N { r.a[i] = self.a[i].wrapping_add(o.a[i]); if r.a[i] % 97 > most { return None; } }
        Some(r)
    }
    #[inline(never)]
    fn at(&self, o: &Self, i: usize) -> Self {
        let mut r = *self;
        r.a[N - 1] = o.a[0];
        r.a[0] = o.a[i];
        r
    }
    fn sum(&self) -> u64 { self.a.iter().fold(0, |h, x| h.wrapping_mul(31).wrapping_add(*x)) }
}
fn turns<const N: usize>(n: usize) -> u64 {
    let (a, b) = (M::<N>::new(5), M::<N>::new(11));
    let mut r = a;
    let mut h = 0u64;
    for k in 0..n {
        r = r.mul(&b);
        r = a.mul(&r);
        if k % 3 == 1 { r = r.mul(&r); }
        let old = r;
        r = r.mul(&old);
        h = h.wrapping_mul(17) ^ r.sum() ^ old.sum();
        match r.checked(&a, 90) { Some(x) => r = x, None => { r = r.at(&b, k % N); h ^= 5; } }
        let p = r.a[N / 2];
        let s = b.mul(&r);
        h ^= p;
        r = s;
        h ^= r.a[N / 2];
        let (mut x, mut y) = (r, s);
        for _ in 0..k % 4 { (x, y) = (y.mul(&x), x.mul(&y)); }
        h ^= x.sum() ^ y.sum();
    }
    h
}
struct Loud(M<9>, &'static str);
impl Drop for Loud { fn drop(&mut self) { println!("drop {} {}", self.1, self.0.sum()); } }
struct World { m: M<9>, n: u32 }
fn fields(w: &mut World, b: &M<9>, i: usize) {
    for k in 0..4 { w.m = w.m.mul(b); w.n += 1; w.m = b.mul(&w.m); if k == 3 { w.m = w.m.at(b, i); } }
}
fn main() {
    let n = std::env::args().count() * 9;
    println!("{} {} {} {} {} {}", turns::<2>(n), turns::<3>(n), turns::<4>(n), turns::<9>(n), turns::<16>(n), turns::<40>(n));
    let (a, b) = (M::<9>::new(3), M::<9>::new(8));
    let mut l = Loud(a, "l");
    for _ in 0..n { l.0 = l.0.mul(&b); l.0 = a.mul(&l.0); }
    println!("{}", l.0.sum());
    let mut w = World { m: a, n: 0 };
    fields(&mut w, &b, 8);
    println!("{} {}", w.m.sum(), w.n);
    let mut all = vec![a; 3];
    for k in 0..n { let i = k % 3; all[i] = all[i].mul(&all[(i + 1) % 3]); all[i] = b.mul(&all[i]); }
    println!("{:?}", all.iter().map(|m| m.sum()).collect::<Vec<_>>());
    let mut shared = World { m: a, n: 0 };
    shared.m = shared.m.mul(&b);
    fields(&mut shared, &b, 8);
    println!("{} {}", shared.m.sum(), shared.n);
}
