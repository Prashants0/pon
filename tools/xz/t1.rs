use std::cell::Cell; use std::cmp::Ordering; use std::collections::BTreeMap; use std::panic::*;
thread_local! { static CMP: Cell<i64> = const { Cell::new(-1) }; static LIVE: Cell<i64> = const { Cell::new(0) }; }
struct E(u32, u32); impl E { fn new(a: u32, b: u32) -> E { LIVE.set(LIVE.get() + 1); E(a, b) } } impl Drop for E { fn drop(&mut self) { LIVE.set(LIVE.get() - 1); print!("{}.{} ", self.0, self.1) } }
impl PartialEq for E { fn eq(&self, o: &E) -> bool { self.0 == o.0 } } impl Eq for E {} impl PartialOrd for E { fn partial_cmp(&self, o: &E) -> Option<Ordering> { Some(self.cmp(o)) } }
impl Ord for E { fn cmp(&self, o: &E) -> Ordering { let n = CMP.get(); if n >= 0 { CMP.set(n - 1); if n == 0 { panic!("cmp") } } self.0.cmp(&o.0) } }
fn main() {
    for na in 0..7u32 { for nb in 0..5u32 { for off in 0..4u32 { for p in 0..14i64 {
        let mut m: BTreeMap<E, E> = (0..na).map(|i| (E::new(i * 2, 1), E::new(i, 11))).collect(); let mut o: BTreeMap<E, E> = (0..nb).map(|i| (E::new(i * 3 + off, 2), E::new(i, 12))).collect();
        CMP.set(p); let ok = catch_unwind(AssertUnwindSafe(|| m.append(&mut o))).is_ok(); CMP.set(-1);
        println!("| {na} {nb} {off} {p} {ok} {:?} {:?}", m.iter().map(|(k, v)| (k.0, k.1, v.0, v.1)).collect::<Vec<_>>(), o.len()); drop(m); drop(o); println!("; {}", LIVE.get());
    } } } }
}
