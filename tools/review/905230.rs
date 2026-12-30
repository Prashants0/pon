#[inline(never)] fn g0_0(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = b.one(); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { r = r.same(&b); h ^= r.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g0_1(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = T0::new(k0); let mut s = T0::new(2); let mut t = b.mul(&s);
    for k in 0..n { r = t.mul(&t); { let mut o = t; o.turn(&t); r = o.add(&t); } { let o = r; r = r.mul(&b); h ^= o.sum(); } t = T0::new(k).mul(&t); if k == n / 2 { return h ^ s.sum(); } }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g0_2(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = b.mul(&c); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { r = T0::mix(&t, &s, &t); h = h.rotate_left(5) ^ r.sum(); { let o = r; r = r.mul(&b); h ^= o.sum(); s = o; } s = s.long(&b, k % 5); h = h.rotate_left(3) ^ s.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g0_3(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = b.one(); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { if k == 4 { return s.sum(); } s.turn(&b); s = t.long(&r, k % 5); r = r.mul(&b); h ^= r.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g0_4(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = b.mul(&c); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { r = t.mul(&r);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g0_5(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = T0::new(k0); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { s = T0::mix(&r, &r, &t); t = T0 { f0: c.f0, ..r }; if k == 4 { return s.sum(); } t = c.mul(&r); h ^= r.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g0_6(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = b.one(); let mut s = T0::new(2); let mut t = b.mul(&s);
    for k in 0..n { r = r.mul(&b); s = T0::mix(&s, &s, &b); r = s.mul(&r); r = b.mul(&s);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g0_7(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = b.one(); let mut s = T0::new(2); let mut t = b.mul(&s);
    for k in 0..n { r = r.mul(&r); r = r.mul(&b); t.turn(&b); s = s.mul(&s); h = h.rotate_left(3) ^ s.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g0_8(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = b.mul(&c); let mut s = T0::new(2); let mut t = b.mul(&s);
    for k in 0..n { s = T0::mix(&s, &s, &c); { let o = r; r = r.mul(&b); h ^= o.sum(); } s = r.mul(&r);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[derive(Clone, Copy)] struct T0 { f0: f64, f1: f64, f2: f64, f3: f64, f4: f64, f5: f64 }
impl T0 {
     fn new(n: usize) -> Self { T0 { f0: (n * 2) as f64 * 0.25, f1: (n * 3) as f64 * 0.25, f2: (n * 4) as f64 * 0.25, f3: (n * 5) as f64 * 0.25, f4: (n * 6) as f64 * 0.25, f5: (n * 7) as f64 * 0.25 } }
    #[inline(never)] fn mul(&self, b: &Self) -> Self { T0 { f0: self.f1 * 0.5 + b.f5 + 0.0, f1: self.f4 * 0.5 + b.f2 + 1.0, f2: self.f0 * 0.5 + b.f0 + 2.0, f3: self.f1 * 0.5 + b.f2 + 3.0, f4: self.f1 * 0.5 + b.f5 + 4.0, f5: self.f1 * 0.5 + b.f5 + 5.0 } }
     fn add(self, b: &Self) -> Self { T0 { f0: self.f0 * 0.5 + b.f0 + 0.0, f1: self.f2 * 0.5 + b.f2 + 1.0, f2: self.f5 * 0.5 + b.f2 + 2.0, f3: self.f4 * 0.5 + b.f5 + 3.0, f4: self.f3 * 0.5 + b.f4 + 4.0, f5: self.f3 * 0.5 + b.f3 + 5.0 } }
    #[inline(never)] fn one(&self) -> Self { T0 { f0: self.f5 * 0.5 + self.f4 + 0.0, f1: self.f0 * 0.5 + self.f2 + 1.0, f2: self.f3 * 0.5 + self.f5 + 2.0, f3: self.f5 * 0.5 + self.f0 + 3.0, f4: self.f5 * 0.5 + self.f0 + 4.0, f5: self.f4 * 0.5 + self.f5 + 5.0 } }
    #[inline(never)] fn mix(a: &Self, b: &Self, c: &Self) -> Self { let t = a.mul(c); if std::ptr::eq(a, b) { return t; } t.mul(b) }
    #[inline(never)] fn same(&self, b: &Self) -> Self { let k = std::ptr::eq(self, b) as usize; let mut o = T0 { f0: self.f3 * 0.5 + b.f0 + 0.0, f1: self.f5 * 0.5 + b.f3 + 1.0, f2: self.f3 * 0.5 + b.f5 + 2.0, f3: self.f2 * 0.5 + b.f4 + 3.0, f4: self.f0 * 0.5 + b.f0 + 4.0, f5: self.f1 * 0.5 + b.f4 + 5.0 }; if k == 1 { o = Self::new(1); } o }
    #[inline(never)] fn long(&self, b: &Self, n: usize) -> Self { if n == 0 { return self.one(); } let t = self.mul(b); if n % 3 == 0 { return b.long(&t, n - 1); } let u = t.long(self, n - 1); u.mul(&t) }
    #[inline(never)] fn may(&self, n: usize) -> Option<Self> { if n % 3 == 1 { None } else { Some(self.mul(self)) } }
    #[inline(never)] fn res(&self, n: usize) -> Result<Self, u64> { if n % 4 == 1 { Err(self.sum()) } else { Ok(self.one()) } }
    #[inline(never)] fn pair(&self, b: &Self) -> (Self, Self) { (self.mul(b), b.mul(self)) }
    #[inline(never)] fn turn(&mut self, b: &Self) { let t = self.mul(b); *self = t; }
     fn pick<'a>(&'a self, b: &'a Self, n: usize) -> &'a Self { if n % 2 == 0 { self } else { b } }
     fn sum(&self) -> u64 { let mut h = 7u64; h = h.wrapping_mul(31).wrapping_add(self.f0.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f1.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f2.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f3.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f4.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f5.to_bits()); h }
}
#[derive(Clone, Copy)] struct W0 { n: usize, a: T0, b: T0 }
#[inline(never)] fn g1_0(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = b.mul(&c); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { { let o = r; r = s; s = o; } s = s.mul(&s);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g1_1(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = b.one(); let mut s = T1::new(2); let mut t = b.mul(&s);
    for k in 0..n { s = b.mul(&b); t = s.mul(&t);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g1_2(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = b.mul(&c); let mut s = T1::new(2); let mut t = b.mul(&s);
    for k in 0..n { r = r.mul(&r); { let o = r; r = r.mul(&t); h ^= o.sum(); } t = T1::new(k).mul(&t);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g1_3(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = b.mul(&c); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { r = r.mul(&r); r = s.mul(&b); r = t.long(&c, k % 5); { let o = r; let p = o; t = p.mul(&o); }  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g1_4(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = b.one(); let mut s = T1::new(2); let mut t = b.mul(&s);
    for k in 0..n { t = r.same(&r); r = s;  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g1_5(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = T1::new(k0); let mut s = T1::new(2); let mut t = b.mul(&s);
    for k in 0..n { r = s.mul(&c); s = s.mul(&s); t = t.mul(&t);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g1_6(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = b.one(); let mut s = T1::new(2); let mut t = b.mul(&s);
    for k in 0..n { if k == 5 { return h ^ r.sum(); } t = s.mul(&s); t = b.mul(&s); h ^= r.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g1_7(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = T1::new(k0); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { s.turn(&b); h ^= r.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g1_8(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = T1::new(k0); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { t = t.same(&t);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[derive(Clone, Copy)] #[repr(C)] struct T1 { f0: u64, f1: Option<u32>, f2: f64, f3: f64 }
impl T1 {
     fn new(n: usize) -> Self { T1 { f0: (n * 3) as u64, f1: if n % 2 == 0 { None } else { Some(n as u32) }, f2: (n * 4) as f64 * 0.25, f3: (n * 5) as f64 * 0.25 } }
     fn mul(&self, b: &Self) -> Self { T1 { f0: self.f0.wrapping_mul(3).wrapping_add(b.f0).rotate_left(1) ^ 0, f1: match (self.f1, b.f1) { (Some(x), Some(y)) if x != y => Some(x ^ y), (Some(x), _) => { if x % 3 == 0 { None } else { Some(x / 2) } }, (None, y) => y.or(Some(2)) }, f2: self.f3 * 0.5 + b.f3 + 2.0, f3: self.f2 * 0.5 + b.f2 + 3.0 } }
     fn add(self, b: &Self) -> Self { T1 { f0: self.f0.wrapping_mul(3).wrapping_add(b.f0).rotate_left(1) ^ 0, f1: match (self.f1, b.f1) { (Some(x), Some(y)) if x != y => Some(x ^ y), (Some(x), _) => { if x % 3 == 0 { None } else { Some(x / 2) } }, (None, y) => y.or(Some(2)) }, f2: self.f3 * 0.5 + b.f3 + 2.0, f3: self.f2 * 0.5 + b.f2 + 3.0 } }
     fn one(&self) -> Self { T1 { f0: self.f0.wrapping_mul(3).wrapping_add(self.f0).rotate_left(1) ^ 0, f1: match (self.f1, self.f1) { (Some(x), Some(y)) if x != y => Some(x ^ y), (Some(x), _) => { if x % 3 == 0 { None } else { Some(x / 2) } }, (None, y) => y.or(Some(2)) }, f2: self.f3 * 0.5 + self.f2 + 2.0, f3: self.f2 * 0.5 + self.f3 + 3.0 } }
    #[inline(never)] fn mix(a: &Self, b: &Self, c: &Self) -> Self { let t = a.mul(c); if std::ptr::eq(a, b) { return t; } t.mul(b) }
     fn same(&self, b: &Self) -> Self { let k = std::ptr::eq(self, b) as usize; let mut o = T1 { f0: self.f0.wrapping_mul(3).wrapping_add(b.f0).rotate_left(1) ^ 0, f1: match (self.f1, b.f1) { (Some(x), Some(y)) if x != y => Some(x ^ y), (Some(x), _) => { if x % 3 == 0 { None } else { Some(x / 2) } }, (None, y) => y.or(Some(2)) }, f2: self.f3 * 0.5 + b.f2 + 2.0, f3: self.f2 * 0.5 + b.f3 + 3.0 }; if k == 1 { o = Self::new(1); } o }
    #[inline(never)] fn long(&self, b: &Self, n: usize) -> Self { if n == 0 { return self.one(); } let t = self.mul(b); if n % 3 == 0 { return b.long(&t, n - 1); } let u = t.long(self, n - 1); u.mul(&t) }
     fn may(&self, n: usize) -> Option<Self> { if n % 3 == 1 { None } else { Some(self.mul(self)) } }
    #[inline(never)] fn res(&self, n: usize) -> Result<Self, u64> { if n % 4 == 1 { Err(self.sum()) } else { Ok(self.one()) } }
    #[inline(never)] fn pair(&self, b: &Self) -> (Self, Self) { (self.mul(b), b.mul(self)) }
     fn turn(&mut self, b: &Self) { let t = self.mul(b); *self = t; }
    #[inline(never)] fn pick<'a>(&'a self, b: &'a Self, n: usize) -> &'a Self { if n % 2 == 0 { self } else { b } }
    #[inline(never)] fn sum(&self) -> u64 { let mut h = 7u64; h = h.wrapping_mul(31).wrapping_add(self.f0 as u64); h = h.wrapping_mul(31).wrapping_add(self.f1.map_or(77, |x| x as u64)); h = h.wrapping_mul(31).wrapping_add(self.f2.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f3.to_bits()); h }
}
#[derive(Clone, Copy)] struct W1 { n: usize, a: T1, b: T1 }
#[inline(never)] fn g2_0(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = T2::new(k0); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { r = b.same(&b); t = b.mul(&r); { let mut o = r; o.turn(&s); r = o.add(&s); } r = r; h ^= r.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g2_1(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = b.mul(&c); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { { let o = r; r = r.mul(&s); h ^= o.sum(); s = o; } t = s.mul(&b); { let o = r; r = r.mul(&t); h ^= o.sum(); s = o; } h ^= r.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g2_2(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = b.mul(&c); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { s = s.mul(&b); t = T2::new(k).mul(&c); r = T2 { f0: c.f0, ..r }; std::mem::swap(&mut r, &mut s); if k == n / 2 { return h ^ s.sum(); } }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g2_3(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = b.one(); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { s = t.mul(&b);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g2_4(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = b.mul(&c); let mut s = T2::new(2); let mut t = b.mul(&s);
    for k in 0..n { s = T2::new(k).mul(&r);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g2_5(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = T2::new(k0); let mut s = T2::new(2); let mut t = b.mul(&s);
    for k in 0..n { s = s.mul(&s); { let o = r; r = s; s = t; t = o; }  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g2_6(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = b.mul(&c); let mut s = T2::new(2); let mut t = b.mul(&s);
    for k in 0..n { if k == 5 { return h ^ r.sum(); } s = r.mul(&b); t = t.same(&c);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g2_7(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = b.one(); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { r = b.mul(&b); h = h.rotate_left(5) ^ r.sum(); h = h.rotate_left(3) ^ s.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g2_8(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = b.one(); let mut s = T2::new(2); let mut t = b.mul(&s);
    for k in 0..n { if k % 2 == 0 { h = h.rotate_left(5) ^ t.sum(); t = t.mul(&c); } else { t = T2::mix(&r, &r, &t); h = h.rotate_left(5) ^ t.sum(); }  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[derive(Clone, Copy)] struct T2 { f0: f64, f1: f64, f2: f64, f3: f64, f4: f64, f5: f64, f6: f64, f7: f64, f8: f64, f9: f64, f10: f64, f11: f64, f12: f64, f13: f64, f14: f64, f15: f64 }
impl T2 {
     fn new(n: usize) -> Self { T2 { f0: (n * 2) as f64 * 0.25, f1: (n * 3) as f64 * 0.25, f2: (n * 4) as f64 * 0.25, f3: (n * 5) as f64 * 0.25, f4: (n * 6) as f64 * 0.25, f5: (n * 7) as f64 * 0.25, f6: (n * 8) as f64 * 0.25, f7: (n * 9) as f64 * 0.25, f8: (n * 10) as f64 * 0.25, f9: (n * 11) as f64 * 0.25, f10: (n * 12) as f64 * 0.25, f11: (n * 13) as f64 * 0.25, f12: (n * 14) as f64 * 0.25, f13: (n * 15) as f64 * 0.25, f14: (n * 16) as f64 * 0.25, f15: (n * 17) as f64 * 0.25 } }
    #[inline(never)] fn mul(&self, b: &Self) -> Self { T2 { f0: self.f9 * 0.5 + b.f3 + 0.0, f1: self.f10 * 0.5 + b.f7 + 1.0, f2: self.f3 * 0.5 + b.f0 + 2.0, f3: self.f14 * 0.5 + b.f5 + 3.0, f4: self.f3 * 0.5 + b.f3 + 4.0, f5: self.f9 * 0.5 + b.f7 + 5.0, f6: self.f12 * 0.5 + b.f6 + 6.0, f7: self.f1 * 0.5 + b.f4 + 7.0, f8: self.f14 * 0.5 + b.f7 + 8.0, f9: self.f1 * 0.5 + b.f13 + 9.0, f10: self.f9 * 0.5 + b.f3 + 10.0, f11: self.f6 * 0.5 + b.f15 + 11.0, f12: self.f13 * 0.5 + b.f2 + 12.0, f13: self.f9 * 0.5 + b.f15 + 13.0, f14: self.f1 * 0.5 + b.f8 + 14.0, f15: self.f0 * 0.5 + b.f9 + 15.0 } }
     fn add(self, b: &Self) -> Self { T2 { f0: self.f15 * 0.5 + b.f1 + 0.0, f1: self.f0 * 0.5 + b.f8 + 1.0, f2: self.f8 * 0.5 + b.f2 + 2.0, f3: self.f1 * 0.5 + b.f3 + 3.0, f4: self.f7 * 0.5 + b.f2 + 4.0, f5: self.f13 * 0.5 + b.f3 + 5.0, f6: self.f1 * 0.5 + b.f11 + 6.0, f7: self.f7 * 0.5 + b.f0 + 7.0, f8: self.f10 * 0.5 + b.f0 + 8.0, f9: self.f8 * 0.5 + b.f4 + 9.0, f10: self.f8 * 0.5 + b.f1 + 10.0, f11: self.f7 * 0.5 + b.f14 + 11.0, f12: self.f13 * 0.5 + b.f4 + 12.0, f13: self.f3 * 0.5 + b.f5 + 13.0, f14: self.f15 * 0.5 + b.f9 + 14.0, f15: self.f14 * 0.5 + b.f0 + 15.0 } }
    #[inline(never)] fn one(&self) -> Self { T2 { f0: self.f14 * 0.5 + self.f14 + 0.0, f1: self.f3 * 0.5 + self.f9 + 1.0, f2: self.f6 * 0.5 + self.f2 + 2.0, f3: self.f0 * 0.5 + self.f15 + 3.0, f4: self.f10 * 0.5 + self.f15 + 4.0, f5: self.f3 * 0.5 + self.f8 + 5.0, f6: self.f3 * 0.5 + self.f12 + 6.0, f7: self.f14 * 0.5 + self.f5 + 7.0, f8: self.f15 * 0.5 + self.f5 + 8.0, f9: self.f0 * 0.5 + self.f0 + 9.0, f10: self.f11 * 0.5 + self.f10 + 10.0, f11: self.f8 * 0.5 + self.f7 + 11.0, f12: self.f3 * 0.5 + self.f4 + 12.0, f13: self.f10 * 0.5 + self.f11 + 13.0, f14: self.f5 * 0.5 + self.f13 + 14.0, f15: self.f10 * 0.5 + self.f4 + 15.0 } }
    #[inline(never)] fn mix(a: &Self, b: &Self, c: &Self) -> Self { let t = a.mul(c); if std::ptr::eq(a, b) { return t; } t.mul(b) }
     fn same(&self, b: &Self) -> Self { let k = std::ptr::eq(self, b) as usize; let mut o = T2 { f0: self.f4 * 0.5 + b.f10 + 0.0, f1: self.f6 * 0.5 + b.f11 + 1.0, f2: self.f1 * 0.5 + b.f15 + 2.0, f3: self.f3 * 0.5 + b.f2 + 3.0, f4: self.f11 * 0.5 + b.f14 + 4.0, f5: self.f14 * 0.5 + b.f6 + 5.0, f6: self.f12 * 0.5 + b.f2 + 6.0, f7: self.f12 * 0.5 + b.f12 + 7.0, f8: self.f1 * 0.5 + b.f0 + 8.0, f9: self.f13 * 0.5 + b.f8 + 9.0, f10: self.f10 * 0.5 + b.f1 + 10.0, f11: self.f14 * 0.5 + b.f13 + 11.0, f12: self.f1 * 0.5 + b.f10 + 12.0, f13: self.f15 * 0.5 + b.f5 + 13.0, f14: self.f4 * 0.5 + b.f10 + 14.0, f15: self.f0 * 0.5 + b.f7 + 15.0 }; if k == 1 { o = Self::new(1); } o }
    #[inline(never)] fn long(&self, b: &Self, n: usize) -> Self { if n == 0 { return self.one(); } let t = self.mul(b); if n % 3 == 0 { return b.long(&t, n - 1); } let u = t.long(self, n - 1); u.mul(&t) }
    #[inline(never)] fn may(&self, n: usize) -> Option<Self> { if n % 3 == 1 { None } else { Some(self.mul(self)) } }
    #[inline(never)] fn res(&self, n: usize) -> Result<Self, u64> { if n % 4 == 1 { Err(self.sum()) } else { Ok(self.one()) } }
    #[inline(never)] fn pair(&self, b: &Self) -> (Self, Self) { (self.mul(b), b.mul(self)) }
    #[inline(never)] fn turn(&mut self, b: &Self) { let t = self.mul(b); *self = t; }
     fn pick<'a>(&'a self, b: &'a Self, n: usize) -> &'a Self { if n % 2 == 0 { self } else { b } }
     fn sum(&self) -> u64 { let mut h = 7u64; h = h.wrapping_mul(31).wrapping_add(self.f0.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f1.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f2.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f3.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f4.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f5.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f6.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f7.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f8.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f9.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f10.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f11.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f12.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f13.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f14.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f15.to_bits()); h }
}
#[derive(Clone, Copy)] struct W2 { n: usize, a: T2, b: T2 }
fn main() {
    for k in 0..4 {
        println!("g0_0 {k} {:x} {:x}", g0_0(k, k * 3), 0);
        println!("g0_1 {k} {:x} {:x}", g0_1(k, k * 3), 0);
        println!("g0_2 {k} {:x} {:x}", g0_2(k, k * 3), 0);
        println!("g0_3 {k} {:x} {:x}", g0_3(k, k * 3), 0);
        println!("g0_4 {k} {:x} {:x}", g0_4(k, k * 3), 0);
        println!("g0_5 {k} {:x} {:x}", g0_5(k, k * 3), 0);
        println!("g0_6 {k} {:x} {:x}", g0_6(k, k * 3), 0);
        println!("g0_7 {k} {:x} {:x}", g0_7(k, k * 3), 0);
        println!("g0_8 {k} {:x} {:x}", g0_8(k, k * 3), 0);
        println!("g1_0 {k} {:x} {:x}", g1_0(k, k * 3), 0);
        println!("g1_1 {k} {:x} {:x}", g1_1(k, k * 3), 0);
        println!("g1_2 {k} {:x} {:x}", g1_2(k, k * 3), 0);
        println!("g1_3 {k} {:x} {:x}", g1_3(k, k * 3), 0);
        println!("g1_4 {k} {:x} {:x}", g1_4(k, k * 3), 0);
        println!("g1_5 {k} {:x} {:x}", g1_5(k, k * 3), 0);
        println!("g1_6 {k} {:x} {:x}", g1_6(k, k * 3), 0);
        println!("g1_7 {k} {:x} {:x}", g1_7(k, k * 3), 0);
        println!("g1_8 {k} {:x} {:x}", g1_8(k, k * 3), 0);
        println!("g2_0 {k} {:x} {:x}", g2_0(k, k * 3), 0);
        println!("g2_1 {k} {:x} {:x}", g2_1(k, k * 3), 0);
        println!("g2_2 {k} {:x} {:x}", g2_2(k, k * 3), 0);
        println!("g2_3 {k} {:x} {:x}", g2_3(k, k * 3), 0);
        println!("g2_4 {k} {:x} {:x}", g2_4(k, k * 3), 0);
        println!("g2_5 {k} {:x} {:x}", g2_5(k, k * 3), 0);
        println!("g2_6 {k} {:x} {:x}", g2_6(k, k * 3), 0);
        println!("g2_7 {k} {:x} {:x}", g2_7(k, k * 3), 0);
        println!("g2_8 {k} {:x} {:x}", g2_8(k, k * 3), 0);
    }
    println!("{:x}", g1_8(3, 9));
}
