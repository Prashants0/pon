use std::sync::*; use std::panic::*;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
struct E(D); impl std::fmt::Debug for E { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("E") } }
fn mk(i: i32) -> Result<D, E> { if i > 0 { Err(E(D(i))) } else { Ok(D(i)) } }
struct G<'a> { of: &'a Mutex<i32>, n: i32 } impl Drop for G<'_> { fn drop(&mut self) { println!("g{} {}", self.n, self.of.is_poisoned()) } }
struct P<T> { data: T } impl<T> std::fmt::Debug for P<T> { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("P") } }
fn lock(m: &Mutex<i32>, n: i32) -> Result<G<'_>, P<G<'_>>> { let g = G { of: m, n }; if n > 0 { Err(P { data: g }) } else { Ok(g) } }
fn main() {
    println!("1 {}", catch_unwind(|| mk(1).unwrap().0).is_err());
    let m = Mutex::new(1);
    println!("2 {}", catch_unwind(|| lock(&m, 1).unwrap().n).is_err());
    println!("3 {}", catch_unwind(|| lock(&m, 2).expect("k").n).is_err());
    println!("4 {}", catch_unwind(|| { let g = lock(&m, 3).unwrap(); g.n }).is_err());
    println!("5 {}", catch_unwind(|| Err::<i32, _>(PoisonError::new(D(5))).unwrap()).is_err());
    let _ = catch_unwind(|| { let _g = m.lock().unwrap(); panic!() });
    println!("6 {}", catch_unwind(|| *m.lock().unwrap()).is_err());
    println!("  {}", matches!(m.try_lock(), Err(TryLockError::WouldBlock)));
    let m = Mutex::new(1i32); let _ = catch_unwind(|| { let _g = m.lock().unwrap(); panic!() });
    println!("7 {}", catch_unwind(|| *m.lock().expect("lock")).is_err());
    println!("  {}", matches!(m.try_lock(), Err(TryLockError::WouldBlock)));
    let m = Mutex::new(1i32); let _ = catch_unwind(|| { let _g = m.lock().unwrap(); panic!() });
    println!("8 {}", catch_unwind(|| match m.lock() { Ok(g) => *g, Err(e) => panic!("{e}") }).is_err());
    println!("  {}", matches!(m.try_lock(), Err(TryLockError::WouldBlock)));
    let m = Mutex::new(1i32); let _ = catch_unwind(|| { let _g = m.lock().unwrap(); panic!() });
    println!("9 {}", catch_unwind(|| m.lock().unwrap_or_else(|e| panic!("{e}")).abs()).is_err());
    println!("  {}", matches!(m.try_lock(), Err(TryLockError::WouldBlock)));
    println!("10 {}", catch_unwind(|| Err::<i32, _>(PoisonError::new(m.try_lock().map_err(|e| match e { TryLockError::Poisoned(p) => p.into_inner(), _ => panic!("held") }).err().unwrap())).unwrap()).is_err());
    println!("  {}", matches!(m.try_lock(), Err(TryLockError::WouldBlock)));
}
