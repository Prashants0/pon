use std::cell::Cell; use std::collections::*; use std::panic::*;
thread_local! { static DRO: Cell<i64> = const { Cell::new(-1) }; static LIVE: Cell<i64> = const { Cell::new(0) }; }
#[derive(PartialEq, Eq, PartialOrd, Ord)] struct E(u32, u32); impl E { fn new(a: u32, b: u32) -> E { LIVE.set(LIVE.get() + 1); E(a, b) } }
impl Drop for E { fn drop(&mut self) { LIVE.set(LIVE.get() - 1); print!("{}.{} ", self.0, self.1); let n = DRO.get(); if n >= 0 { DRO.set(n - 1); if n == 0 { panic!("drop") } } } }
fn mk(n: u32, st: u32, off: u32, t: u32) -> BTreeMap<E, E> { (0..n).map(|i| (E::new(i * st + off, t), E::new(i, t + 10))).collect() }
fn main() {
    for op in 0..12u32 { for na in [0u32, 1, 2, 5, 11, 12, 30] { for nb in [0u32, 1, 3, 12] { for p in 0..9i64 {
        let mut m = mk(na, 2, 0, 1); let mut o = mk(nb, 3, 0, 2); let key = E::new(4, 0); println!("\n# {op} {na} {nb} {p}");
        DRO.set(p); let ok = catch_unwind(AssertUnwindSafe(|| match op {
            0 => m.append(&mut o), 1 => { let x = m.split_off(&key); o = x; } 2 => { drop(m.split_off(&key)); } 3 => m.retain(|k, _| k.0 % 4 == 0), 4 => m.clear(), 5 => { m.insert(E::new(4, 9), E::new(9, 9)); } 6 => { m.remove(&key); }
            7 => { let x = std::mem::take(&mut m); drop(x); } 8 => { let mut i = std::mem::take(&mut m).into_iter(); i.next(); i.next_back(); drop(i); } 9 => { *m.entry(E::new(4, 8)).or_insert(E::new(1, 1)) = E::new(2, 2); } 10 => { m = std::mem::take(&mut o); } _ => { m.pop_first(); m.pop_last(); m.extend(std::mem::take(&mut o)); }
        })).is_ok(); DRO.set(-1);
        println!("| {ok} {} {} live {}", m.len(), o.len(), LIVE.get()); print!("m "); for (k, v) in &m { print!("{}.{}={}.{} ", k.0, k.1, v.0, v.1) } print!("o "); for (k, v) in &o { print!("{}.{} ", k.0, v.0) } println!();
        m.retain(|_, _| true); m.insert(E::new(100, 1), E::new(5, 5)); println!("{} {}", m.len(), m.contains_key(&key)); drop(m); drop(o); drop(key); println!("; {}", LIVE.get()); LIVE.set(0);
    } } } }
}
