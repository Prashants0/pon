// bool niches of mixed types: every place where locals go to memory
#[derive(Debug, Clone, Copy, PartialEq)] struct P { x: u32, b: bool }
#[derive(Debug, Clone, Copy, PartialEq)] struct Q { b: bool, c: bool, x: u16 }
#[derive(Debug, Clone, Copy, PartialEq)] enum E { A(P), B(f32), C }
#[derive(Debug, Clone, Copy, PartialEq)] enum F { A((i16, bool)), B(u8), C(u16) }
#[derive(Debug, Clone, Copy, PartialEq)] enum G { A([Q; 1]), B(u8, u16), C(i16) }
#[derive(Debug, Clone, Copy, PartialEq)] enum Out<T> { V(T), W, X }
#[derive(Debug, Clone, Copy, PartialEq)] struct In<T> { t: Option<T>, n: u8 }
#[inline(never)] fn mk<T: Copy>(n: usize, x: &[T]) -> Option<T> { if n >= x.len() { None } else { Some(x[n]) } }
#[inline(never)] fn see<T: Copy>(o: &Option<T>) -> u8 { o.is_some() as u8 }
#[inline(never)] fn put<T>(to: &mut T, x: T) { *to = x }
fn go<T: Copy + std::fmt::Debug + PartialEq>(x: &[T]) { for n in 0..=x.len() { let a = mk(n, x); print!("{} ", see(&a)); let b = Some(a); print!("{} {} ", see(&b), b == Some(None)); let c = [a; 2]; print!("{c:?} "); let mut d = Some(x[0]); put(&mut d, a); print!("{d:?} "); let e = Box::new(a); print!("{e:?} "); let f = (1u8, a); let g = &f; print!("{:?} ", g.1); let h = move || a; print!("{:?} ", h()); let i = match a { Some(v) => Out::V(v), None => if n % 2 == 0 { Out::W } else { Out::X } }; let j = vec![i]; print!("{j:?} "); let k = In { t: a, n: 3 }; let l = vec![k, In { n: 4, ..k }]; print!("{l:?} "); let m = Out::V(a); let o = [Some(m), None]; println!("{o:?} {}", o[0].is_none()); } }
fn main() { go(&[E::A(P { x: 5, b: true }), E::A(P { x: 5, b: false }), E::B(1.5), E::C]); go(&[F::A((-1, true)), F::A((3, false)), F::B(9), F::C(700)]); go(&[G::A([Q { b: true, c: false, x: 7 }]), G::A([Q { b: false, c: true, x: 65535 }]), G::B(1, 2), G::C(-3)]); }
