// A bool that is a niche byte in an inner enum lies over a length of the outer one.
#[derive(Debug, Clone, Copy, PartialEq)] enum I { A(u32, bool), C(f32) }
#[derive(Debug, Clone, Copy, PartialEq)] enum O { X(I), Y(usize), S(&'static str) }
#[derive(Debug, Clone, Copy, PartialEq)] struct P { x: u32, b: bool }
#[derive(Debug, Clone, Copy, PartialEq)] enum E { A(P), B(usize), F(f64) }
#[inline(never)] fn a1(o: &mut O, q: &mut u8, n: usize) -> bool { if let O::X(I::A(_, b)) = o { *b = !*b; *q = 7; let r = *b; *o = O::Y(n); return r } false }
#[inline(never)] fn a2(e: &mut E, q: &mut u8, n: usize) -> bool { if let E::A(p) = e { p.b = !p.b; *q = 7; let r = p.b; *e = E::B(n); return r } false }
#[inline(never)] fn a3(e: &mut E, n: usize) -> u32 { let mut s = 0; for i in 0..n { match e { E::A(p) => { s += p.b as u32 + p.x; *e = E::B(i * 3) } E::B(u) => { s += *u as u32; *e = E::A(P { x: i as u32, b: i % 3 == 0 }) } E::F(f) => { s += *f as u32; *e = E::B(9) } } } s }
#[inline(never)] fn a4(o: &mut O, n: usize) -> u32 { let mut s = 0; for i in 0..n { match o { O::X(I::A(x, b)) => { s += *b as u32 + *x; if *b { *b = false } else { *o = O::Y(i * 3) } } O::X(I::C(f)) => { s += *f as u32; *o = O::S("abc") } O::Y(u) => { s += *u as u32; *o = O::X(I::A(i as u32, i % 3 == 0)) } O::S(t) => { s += t.len() as u32; *o = O::X(I::C(i as f32)) } } } s }
#[inline(never)] fn a5(v: &mut [O], c: &[bool], n: usize) { for (i, o) in v.iter_mut().enumerate() { let new = if c[i % c.len()] { O::X(I::A(n as u32, c[(i + 1) % c.len()])) } else if i % 5 == 0 { O::Y(n + i) } else { O::X(I::C(1.5)) }; let old = std::mem::replace(o, new); if old == new { *o = O::S("same") } } }
#[inline(never)] fn a6(c: bool, d: bool, x: u32, y: usize) -> [Option<E>; 2] { let e = if c { Some(E::A(P { x, b: d })) } else if d { None } else { Some(E::B(y)) }; let f = match e { Some(E::A(mut p)) => { p.b = !p.b; Some(E::A(p)) } Some(E::B(n)) => Some(E::B(n ^ 256)), o => o }; [e, f] }
fn main() {
    let mut q = 0;
    for b in [false, true] { let mut o = O::X(I::A(3, b)); println!("{} {o:?}", a1(&mut o, &mut q, 1 << 32)); let mut e = E::A(P { x: 3, b }); println!("{} {e:?} {q}", a2(&mut e, &mut q, usize::MAX)); }
    for n in 0..9 { let mut e = E::F(2.0); println!("{} {e:?}", a3(&mut e, n)); let mut o = O::Y(n); println!("{} {o:?}", a4(&mut o, n)); let mut o = O::X(I::C(2.0)); println!("{} {o:?}", a4(&mut o, n)); }
    let mut v = vec![O::Y(1), O::X(I::A(2, true)), O::S("x"), O::X(I::C(1.5)), O::X(I::A(2, false)), O::X(I::C(1.5)), O::Y(3)];
    a5(&mut v, &[true, false, true, true, false], 2); println!("{v:?}"); a5(&mut v, &[false], 2); println!("{v:?}"); a5(&mut v, &[true, false], 2); println!("{v:?}");
    for c in [false, true] { for d in [false, true] { println!("{:?}", a6(c, d, 0, 0)); println!("{:?}", a6(c, d, u32::MAX, usize::MAX)); } }
}
