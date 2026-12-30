// Results that go from call to call by hand: swaps, aliasing, a reference that lives on, early return.
#[derive(Clone, Copy, Debug, PartialEq)] struct M { a: [f64; 4] }
impl M {
    #[inline(never)] fn mul(&self, b: &M) -> M { let mut o = M { a: [0.0; 4] }; for i in 0..4 { o.a[i] = self.a[3 - i] * 0.5 + b.a[(i + 1) % 4]; } o }
    #[inline(never)] fn two(a: &M, b: &M) -> M { if std::ptr::eq(a, b) { M { a: [9.0; 4] } } else { a.mul(b) } }
    #[inline(never)] fn may(&self, n: usize) -> Option<M> { if n % 3 == 1 { None } else { Some(self.mul(self)) } }
}
#[inline(never)] fn swap(n: usize) -> (M, M) { let mut r = M { a: [1.0, 2.0, 3.0, 4.0] }; let mut s = M { a: [5.0; 4] }; for i in 0..n { let t = r.mul(&s); r = s; s = t; if i == 7 { return (s, r) } } (r, s) }
#[inline(never)] fn own(n: usize) -> M { let mut r = M { a: [1.0, 2.0, 3.0, 4.0] }; for _ in 0..n { r = r.mul(&r); r = M::two(&r, &r); let c = r; r = M::two(&r, &c); r.a[0] += 1.0; } r }
#[inline(never)] fn old(n: usize) -> f64 { let b = M { a: [0.5, 0.25, 1.0, 2.0] }; let mut r = b; let mut sum = 0.0; for _ in 0..n { let o = r; r = r.mul(&b); sum += o.a[0] - r.a[1]; r = o.mul(&r); } sum }
#[inline(never)] fn first(n: usize) -> M { let b = M { a: [0.5, 0.25, 1.0, 2.0] }; let mut r = b; let mut p = b; for i in 0..n { if i > 0 { p = r; } r = p.mul(&r); if let Some(x) = r.may(i) { r = x } else { p = r.mul(&p) } } r.mul(&p) }
#[inline(never)] fn back<'a>(a: &'a M, b: &'a M, n: usize) -> &'a M { if n % 2 == 0 { a } else { b } }
#[inline(never)] fn kept(n: usize) -> M { let b = M { a: [0.5, 0.25, 1.0, 2.0] }; let mut r = b; let mut s = b.mul(&b); for i in 0..n { let q = r; let p = back(&q, &s, i); r = p.mul(&r); let x = p.mul(&r); s = x; } r.mul(&s) }
fn main() { for n in 0..12 { println!("{:?} {:?} {:?} {:?} {:?}", swap(n), own(n), old(n), first(n), kept(n)); } }
