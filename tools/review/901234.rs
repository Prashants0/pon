#[inline(never)] fn g0_0(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = b.one(); let mut s = T0::new(2); let mut t = b.mul(&s);
    for k in 0..n { s.turn(&b);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g0_1(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = T0::new(k0); let mut s = T0::new(2); let mut t = b.mul(&s);
    for k in 0..n { r = r.mul(&r); r = t;  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g0_2(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = b.one(); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { t = s.long(&s, k % 5); r = r.mul(&b);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g0_3(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = b.mul(&c); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { r = r.pick(&c, k).one(); r = r.mul(&c); h = h.rotate_left(5) ^ r.sum(); h ^= r.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g0_4(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = b.one(); let mut s = T0::new(2); let mut t = b.mul(&s);
    for k in 0..n { t = s.mul(&c); t = c.mul(&b);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g0_5(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = b.one(); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { r = r.mul(&b); if k == 4 { return s.sum(); }  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g0_6(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = b.mul(&c); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { t.turn(&b); h = h.rotate_left(3) ^ s.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g0_7(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = T0::new(k0); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { r = r.mul(&r); if k == n / 2 { return h ^ s.sum(); } }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g0_8(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T0::new(k0 + 5); let c = T0::new(k0 + 1); let mut r = T0::new(k0); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { s = T0::new(k).mul(&r); std::mem::swap(&mut r, &mut s);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[derive(Clone, Copy)] struct T0 { f0: u64, f1: Option<u32>, f2: f64, f3: f64 }
impl T0 {
     fn new(n: usize) -> Self { T0 { f0: (n * 3) as u64, f1: if n % 2 == 0 { None } else { Some(n as u32) }, f2: (n * 4) as f64 * 0.25, f3: (n * 5) as f64 * 0.25 } }
    #[inline(never)] fn mul(&self, b: &Self) -> Self { T0 { f0: self.f0.wrapping_mul(3).wrapping_add(b.f0).rotate_left(1) ^ 0, f1: match (self.f1, b.f1) { (Some(x), Some(y)) if x != y => Some(x ^ y), (Some(x), _) => { if x % 3 == 0 { None } else { Some(x / 2) } }, (None, y) => y.or(Some(2)) }, f2: self.f2 * 0.5 + b.f2 + 2.0, f3: self.f2 * 0.5 + b.f2 + 3.0 } }
    #[inline(never)] fn add(self, b: &Self) -> Self { T0 { f0: self.f0.wrapping_mul(3).wrapping_add(b.f0).rotate_left(1) ^ 0, f1: match (self.f1, b.f1) { (Some(x), Some(y)) if x != y => Some(x ^ y), (Some(x), _) => { if x % 3 == 0 { None } else { Some(x / 2) } }, (None, y) => y.or(Some(2)) }, f2: self.f3 * 0.5 + b.f3 + 2.0, f3: self.f2 * 0.5 + b.f3 + 3.0 } }
    #[inline(never)] fn one(&self) -> Self { T0 { f0: self.f0.wrapping_mul(3).wrapping_add(self.f0).rotate_left(1) ^ 0, f1: match (self.f1, self.f1) { (Some(x), Some(y)) if x != y => Some(x ^ y), (Some(x), _) => { if x % 3 == 0 { None } else { Some(x / 2) } }, (None, y) => y.or(Some(2)) }, f2: self.f3 * 0.5 + self.f3 + 2.0, f3: self.f3 * 0.5 + self.f3 + 3.0 } }
    #[inline(never)] fn mix(a: &Self, b: &Self, c: &Self) -> Self { let t = a.mul(c); if std::ptr::eq(a, b) { return t; } t.mul(b) }
     fn same(&self, b: &Self) -> Self { let k = std::ptr::eq(self, b) as usize; let mut o = T0 { f0: self.f0.wrapping_mul(3).wrapping_add(b.f0).rotate_left(1) ^ 0, f1: match (self.f1, b.f1) { (Some(x), Some(y)) if x != y => Some(x ^ y), (Some(x), _) => { if x % 3 == 0 { None } else { Some(x / 2) } }, (None, y) => y.or(Some(2)) }, f2: self.f3 * 0.5 + b.f3 + 2.0, f3: self.f3 * 0.5 + b.f3 + 3.0 }; if k == 1 { o = Self::new(1); } o }
    #[inline(never)] fn long(&self, b: &Self, n: usize) -> Self { if n == 0 { return self.one(); } let t = self.mul(b); if n % 3 == 0 { return b.long(&t, n - 1); } let u = t.long(self, n - 1); u.mul(&t) }
    #[inline(never)] fn may(&self, n: usize) -> Option<Self> { if n % 3 == 1 { None } else { Some(self.mul(self)) } }
    #[inline(never)] fn res(&self, n: usize) -> Result<Self, u64> { if n % 4 == 1 { Err(self.sum()) } else { Ok(self.one()) } }
     fn pair(&self, b: &Self) -> (Self, Self) { (self.mul(b), b.mul(self)) }
     fn turn(&mut self, b: &Self) { let t = self.mul(b); *self = t; }
    #[inline(never)] fn pick<'a>(&'a self, b: &'a Self, n: usize) -> &'a Self { if n % 2 == 0 { self } else { b } }
    #[inline(never)] fn sum(&self) -> u64 { let mut h = 7u64; h = h.wrapping_mul(31).wrapping_add(self.f0 as u64); h = h.wrapping_mul(31).wrapping_add(self.f1.map_or(77, |x| x as u64)); h = h.wrapping_mul(31).wrapping_add(self.f2.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f3.to_bits()); h }
}
#[derive(Clone, Copy)] struct W0 { n: usize, a: T0, b: T0 }
#[inline(never)] fn g1_0(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = b.one(); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { { let o = r; r = s; s = o; } r = s.mul(&r); h = h.rotate_left(3) ^ s.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g1_1(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = T1::new(k0); let mut s = T1::new(2); let mut t = b.mul(&s);
    for k in 0..n { h = h.rotate_left(5) ^ t.sum(); h = h.rotate_left(3) ^ s.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g1_2(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = b.mul(&c); let mut s = T1::new(2); let mut t = b.mul(&s);
    for k in 0..n { { let o = b; let p = o; t = p.mul(&o); } r = c.mul(&r); r = b.mul(&t); t = t.long(&s, k % 5); h ^= r.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g1_3(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = b.mul(&c); let mut s = T1::new(2); let mut t = b.mul(&s);
    for k in 0..n { r = r; s = r.mul(&b); h ^= r.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g1_4(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = b.one(); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { std::mem::swap(&mut r, &mut s); r = s.mul(&b); t = r.mul(&t); t = b.mul(&t); h ^= r.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g1_5(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = b.one(); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { { let mut o = b; o.turn(&t); r = o.add(&r); } s = s.mul(&c); if k == n / 2 { return h ^ s.sum(); } }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g1_6(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = b.one(); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { { let o = r; r = r.mul(&c); h ^= o.sum(); s = o; } t = c.mul(&r); r = T1::mix(&t, &b, &r); h = h.rotate_left(3) ^ s.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g1_7(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = T1::new(k0); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { { let o = r; r = r.mul(&r); h ^= o.sum(); } t = b;  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g1_8(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T1::new(k0 + 5); let c = T1::new(k0 + 1); let mut r = T1::new(k0); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { std::mem::swap(&mut r, &mut s); if k % 3 == 0 { h = h.rotate_left(5) ^ t.sum(); r = c.mul(&r); r = r; } s = T1::mix(&r, &r, &b); s = b.mul(&s);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[derive(Clone, Copy)] struct T1 { f0: f64, f1: f64, f2: f64, f3: f64, f4: f64, f5: f64 }
impl T1 {
    #[inline(never)] fn new(n: usize) -> Self { T1 { f0: (n * 2) as f64 * 0.25, f1: (n * 3) as f64 * 0.25, f2: (n * 4) as f64 * 0.25, f3: (n * 5) as f64 * 0.25, f4: (n * 6) as f64 * 0.25, f5: (n * 7) as f64 * 0.25 } }
     fn mul(&self, b: &Self) -> Self { T1 { f0: self.f4 * 0.5 + b.f4 + 0.0, f1: self.f4 * 0.5 + b.f2 + 1.0, f2: self.f4 * 0.5 + b.f5 + 2.0, f3: self.f3 * 0.5 + b.f0 + 3.0, f4: self.f3 * 0.5 + b.f5 + 4.0, f5: self.f4 * 0.5 + b.f4 + 5.0 } }
    #[inline(never)] fn add(self, b: &Self) -> Self { T1 { f0: self.f0 * 0.5 + b.f5 + 0.0, f1: self.f4 * 0.5 + b.f1 + 1.0, f2: self.f1 * 0.5 + b.f1 + 2.0, f3: self.f1 * 0.5 + b.f2 + 3.0, f4: self.f4 * 0.5 + b.f1 + 4.0, f5: self.f0 * 0.5 + b.f3 + 5.0 } }
    #[inline(never)] fn one(&self) -> Self { T1 { f0: self.f4 * 0.5 + self.f2 + 0.0, f1: self.f0 * 0.5 + self.f4 + 1.0, f2: self.f4 * 0.5 + self.f2 + 2.0, f3: self.f3 * 0.5 + self.f2 + 3.0, f4: self.f0 * 0.5 + self.f4 + 4.0, f5: self.f4 * 0.5 + self.f0 + 5.0 } }
    #[inline(never)] fn mix(a: &Self, b: &Self, c: &Self) -> Self { let t = a.mul(c); if std::ptr::eq(a, b) { return t; } t.mul(b) }
     fn same(&self, b: &Self) -> Self { let k = std::ptr::eq(self, b) as usize; let mut o = T1 { f0: self.f3 * 0.5 + b.f4 + 0.0, f1: self.f5 * 0.5 + b.f3 + 1.0, f2: self.f1 * 0.5 + b.f0 + 2.0, f3: self.f5 * 0.5 + b.f4 + 3.0, f4: self.f4 * 0.5 + b.f1 + 4.0, f5: self.f5 * 0.5 + b.f2 + 5.0 }; if k == 1 { o = Self::new(1); } o }
    #[inline(never)] fn long(&self, b: &Self, n: usize) -> Self { if n == 0 { return self.one(); } let t = self.mul(b); if n % 3 == 0 { return b.long(&t, n - 1); } let u = t.long(self, n - 1); u.mul(&t) }
    #[inline(never)] fn may(&self, n: usize) -> Option<Self> { if n % 3 == 1 { None } else { Some(self.mul(self)) } }
     fn res(&self, n: usize) -> Result<Self, u64> { if n % 4 == 1 { Err(self.sum()) } else { Ok(self.one()) } }
     fn pair(&self, b: &Self) -> (Self, Self) { (self.mul(b), b.mul(self)) }
    #[inline(never)] fn turn(&mut self, b: &Self) { let t = self.mul(b); *self = t; }
     fn pick<'a>(&'a self, b: &'a Self, n: usize) -> &'a Self { if n % 2 == 0 { self } else { b } }
     fn sum(&self) -> u64 { let mut h = 7u64; h = h.wrapping_mul(31).wrapping_add(self.f0.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f1.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f2.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f3.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f4.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f5.to_bits()); h }
}
#[derive(Clone, Copy)] struct W1 { n: usize, a: T1, b: T1 }
#[inline(never)] fn g2_0(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = b.mul(&c); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { t = b.mul(&c); r = r; if k == n / 2 { return h ^ s.sum(); } }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g2_1(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = b.mul(&c); let mut s = T2::new(2); let mut t = b.mul(&s);
    for k in 0..n { std::mem::swap(&mut r, &mut s); t = r.long(&s, k % 5); t = s.mul(&c); if let Some(x) = t.may(k) { r = x; } if k == n / 2 { return h ^ s.sum(); } }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g2_2(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = b.one(); let mut s = T2::new(2); let mut t = b.mul(&s);
    for k in 0..n { { let mut o = b; o.turn(&b); t = o.add(&t); } { let o = (r, s); r = o.1; s = o.0.mul(&o.1); } { let o = r; let p = o; r = p.mul(&o); } s = b.mul(&b);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g2_3(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = b.mul(&c); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { { let mut o = c; o.turn(&b); s = o.add(&c); } h ^= r.sum(); }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g2_4(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = b.one(); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { t.turn(&b);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g2_5(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = b.mul(&c); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { t = t.mul(&t); s = c.mul(&t);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g2_6(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = T2::new(k0); let mut s = c.one(); let mut t = b.mul(&s);
    for k in 0..n { s = r; t = t.long(&c, k % 5); s = b.mul(&c);  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g2_7(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = T2::new(k0); let mut s = T2::new(2); let mut t = b.mul(&s);
    for k in 0..n { h = h.rotate_left(5) ^ b.sum(); if k == n / 2 { return h ^ s.sum(); } }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[inline(never)] fn g2_8(k0: usize, n: usize) -> u64 {
    let mut h = 1u64; let b = T2::new(k0 + 5); let c = T2::new(k0 + 1); let mut r = b.mul(&c); let mut s = T2::new(2); let mut t = b.mul(&s);
    for k in 0..n { r = c.same(&c); r = b.mul(&s); h = h.rotate_left(5) ^ r.sum();  }
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}
#[derive(Clone, Copy)] #[repr(C)] struct T2 { f0: f64, f1: f64, f2: f64, f3: f64 }
impl T2 {
     fn new(n: usize) -> Self { T2 { f0: (n * 2) as f64 * 0.25, f1: (n * 3) as f64 * 0.25, f2: (n * 4) as f64 * 0.25, f3: (n * 5) as f64 * 0.25 } }
    #[inline(never)] fn mul(&self, b: &Self) -> Self { T2 { f0: self.f0 * 0.5 + b.f1 + 0.0, f1: self.f1 * 0.5 + b.f2 + 1.0, f2: self.f0 * 0.5 + b.f1 + 2.0, f3: self.f3 * 0.5 + b.f1 + 3.0 } }
    #[inline(never)] fn add(self, b: &Self) -> Self { T2 { f0: self.f2 * 0.5 + b.f2 + 0.0, f1: self.f0 * 0.5 + b.f1 + 1.0, f2: self.f0 * 0.5 + b.f0 + 2.0, f3: self.f2 * 0.5 + b.f0 + 3.0 } }
    #[inline(never)] fn one(&self) -> Self { T2 { f0: self.f3 * 0.5 + self.f2 + 0.0, f1: self.f1 * 0.5 + self.f2 + 1.0, f2: self.f2 * 0.5 + self.f0 + 2.0, f3: self.f3 * 0.5 + self.f1 + 3.0 } }
    #[inline(never)] fn mix(a: &Self, b: &Self, c: &Self) -> Self { let t = a.mul(c); if std::ptr::eq(a, b) { return t; } t.mul(b) }
    #[inline(never)] fn same(&self, b: &Self) -> Self { let k = std::ptr::eq(self, b) as usize; let mut o = T2 { f0: self.f1 * 0.5 + b.f2 + 0.0, f1: self.f3 * 0.5 + b.f0 + 1.0, f2: self.f0 * 0.5 + b.f1 + 2.0, f3: self.f2 * 0.5 + b.f2 + 3.0 }; if k == 1 { o = Self::new(1); } o }
    #[inline(never)] fn long(&self, b: &Self, n: usize) -> Self { if n == 0 { return self.one(); } let t = self.mul(b); if n % 3 == 0 { return b.long(&t, n - 1); } let u = t.long(self, n - 1); u.mul(&t) }
    #[inline(never)] fn may(&self, n: usize) -> Option<Self> { if n % 3 == 1 { None } else { Some(self.mul(self)) } }
    #[inline(never)] fn res(&self, n: usize) -> Result<Self, u64> { if n % 4 == 1 { Err(self.sum()) } else { Ok(self.one()) } }
     fn pair(&self, b: &Self) -> (Self, Self) { (self.mul(b), b.mul(self)) }
    #[inline(never)] fn turn(&mut self, b: &Self) { let t = self.mul(b); *self = t; }
    #[inline(never)] fn pick<'a>(&'a self, b: &'a Self, n: usize) -> &'a Self { if n % 2 == 0 { self } else { b } }
    #[inline(never)] fn sum(&self) -> u64 { let mut h = 7u64; h = h.wrapping_mul(31).wrapping_add(self.f0.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f1.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f2.to_bits()); h = h.wrapping_mul(31).wrapping_add(self.f3.to_bits()); h }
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
    println!("{:x}", g1_2(3, 9));
}
