use std::collections::*; use std::hash::*; use std::cell::Cell;
#[derive(Default)] struct H(u64); impl Hasher for H { fn finish(&self) -> u64 { self.0.wrapping_mul(0x9E3779B97F4A7C15) } fn write(&mut self, b: &[u8]) { for x in b { self.0 = self.0 * 7 + *x as u64; } } }
#[derive(PartialEq, Eq, Debug)] struct K(u32);
impl Hash for K { fn hash<S: Hasher>(&self, s: &mut S) { print!("h{} ", self.0); s.write_u32(self.0) } }
impl Clone for K { fn clone(&self) -> K { print!("c{} ", self.0); K(self.0) } }
impl Drop for K { fn drop(&mut self) { print!("d{} ", self.0) } }
type M = HashMap<K, u32, BuildHasherDefault<H>>;
fn main() {
    let mut m = M::default();
    for i in 0..20 { m.insert(K(i), i); println!(); }
    println!("-- clone"); let mut c = m.clone(); println!();
    println!("-- remove"); for i in 0..14 { m.remove(&K(i)); } println!();
    println!("-- again"); for i in 40..52 { m.insert(K(i), i); println!(); }
    println!("-- shrink"); for i in 40..50 { m.remove(&K(i)); } println!(); m.shrink_to_fit(); println!();
    println!("-- reserve"); m.reserve(100); println!();
    println!("-- clear"); c.clear(); println!(); println!("-- retain"); m.retain(|k, _| k.0 % 2 == 0); println!();
    println!("-- into"); let v: Vec<K> = m.into_keys().collect(); println!("{v:?}"); drop(v); println!();
    let mut a = M::default(); for i in 0..5 { a.insert(K(i), 0); } let mut b = a.clone(); println!("-- eq"); println!("{}", a == b); println!("-- extend"); b.extend([(K(9), 1), (K(1), 1)]); println!();
    println!("-- clone_from"); a.clone_from(&b); println!(); println!("-- entry"); a.entry(K(3)).or_insert(4); a.entry(K(77)).or_insert(4); println!();
    println!("-- drain"); { let mut d = a.drain(); println!("{:?}", d.next()); } println!(); println!("-- it"); let mut i = b.into_iter(); println!("{:?}", i.next()); drop(i); println!();
    let s: HashSet<K, BuildHasherDefault<H>> = (0..5).map(K).collect(); println!(); let t: HashSet<K, BuildHasherDefault<H>> = (3..7).map(K).collect(); println!("\n-- sets"); let u = &s | &t; println!(); let v = &s & &t; println!(); let w = &s - &t; println!(); let x = &s ^ &t; println!(); println!("{} {}", s == t, s.is_subset(&u)); drop(u); println!(); drop(v); drop(w); drop(x); println!("-- end");
}
