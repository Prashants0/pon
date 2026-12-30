// The same with a hasher of the program.
use std::collections::*;
#[derive(Clone, Default)] struct H; impl std::hash::BuildHasher for H { type Hasher = std::hash::DefaultHasher; fn build_hasher(&self) -> std::hash::DefaultHasher { std::hash::DefaultHasher::new() } }
#[derive(PartialEq, Eq, Hash, PartialOrd, Ord, Clone)] struct D(&'static str, u8);

impl Drop for D { fn drop(&mut self) { print!("{}{} ", self.0, self.1); } }
fn k(i: u8) -> D { D("k", i) } fn v(i: u8) -> D { D("v", i) }
fn hm(n: u8) -> HashMap<D, D, H> { (0..n).map(|i| (k(i), v(i))).collect() }
fn bm(n: u8) -> BTreeMap<D, D> { (0..n).map(|i| (k(i), v(i))).collect() }
macro_rules! t { ($n:expr, $e:expr) => {{ print!("{}: ", $n); { $e; } println!(); }} }
fn main() {
    t!("retain", { let mut m = hm(1); m.retain(|_, _| false); print!("| "); });
    t!("bretain", { let mut m = bm(3); m.retain(|x, _| x.1 == 1); print!("| "); });
    t!("extract", { let mut m = hm(1); m.extract_if(|_, _| true).for_each(drop); print!("| "); });
    t!("extract2", { let mut m = hm(1); let n = m.extract_if(|_, _| true).count(); print!("{n}| "); });
    t!("bextract", { let mut m = bm(3); let n = m.extract_if(.., |_, _| true).count(); print!("{n}| "); });
    t!("remove", { let mut m = hm(1); let x = k(0); m.remove(&x); print!("| "); });
    t!("bremove", { let mut m = bm(1); let x = k(0); m.remove(&x); print!("| "); });
    t!("remove_entry", { let mut m = hm(1); let x = k(0); m.remove_entry(&x); print!("| "); });
    t!("insert", { let mut m = hm(1); m.insert(k(0), v(9)); print!("| "); });
    t!("binsert", { let mut m = bm(1); m.insert(k(0), v(9)); print!("| "); });
    t!("clear", { let mut m = hm(1); m.clear(); print!("| "); });
    t!("bclear", { let mut m = bm(3); m.clear(); print!("| "); });
    t!("drain", { let mut m = hm(1); m.drain(); print!("| "); });
    t!("into_keys", { let m = hm(1); let a: Vec<D> = m.into_keys().collect(); print!("| "); drop(a); });
    t!("into_values", { let m = hm(1); let a: Vec<D> = m.into_values().collect(); print!("| "); drop(a); });
    t!("binto_values", { let m = bm(2); let a: Vec<D> = m.into_values().collect(); print!("| "); drop(a); });
    t!("binto_keys", { let m = bm(2); let a: Vec<D> = m.into_keys().collect(); print!("| "); drop(a); });
    t!("into_iter", { let m = hm(1); for (a, b) in m { print!("{}{}; ", a.1, b.1); } print!("| "); });
    t!("into_drop", { let m = hm(1); let i = m.into_iter(); drop(i); print!("| "); });
    t!("drop", { let _m = hm(1); print!("| "); });
    t!("bdrop", { let _m = bm(3); print!("| "); });
    t!("entry_remove", { let mut m = hm(1); if let hash_map::Entry::Occupied(e) = m.entry(k(0)) { e.remove(); } print!("| "); });
    t!("entry_remove_entry", { let mut m = hm(1); if let hash_map::Entry::Occupied(e) = m.entry(k(0)) { e.remove_entry(); } print!("| "); });
    t!("bentry_remove", { let mut m = bm(1); if let btree_map::Entry::Occupied(e) = m.entry(k(0)) { e.remove(); } print!("| "); });
    t!("entry_insert", { let mut m = hm(1); if let hash_map::Entry::Occupied(mut e) = m.entry(k(0)) { e.insert(v(8)); print!("; "); } print!("| "); });
    t!("or_insert", { let mut m = hm(1); m.entry(k(0)).or_insert(v(7)); print!("| "); });
    t!("bor_insert", { let mut m = bm(1); m.entry(k(0)).or_insert(v(7)); print!("| "); });
    t!("vacant", { let mut m = hm(1); let _ = m.entry(k(5)); print!("| "); });
    t!("extend", { let mut m = hm(1); m.extend([(k(0), v(6))]); print!("| "); });
    t!("bextend", { let mut m = bm(2); m.extend([(k(0), v(6))]); print!("| "); });
    t!("bappend", { let mut m = bm(3); let mut o = bm(2); m.append(&mut o); print!("| "); });
    t!("dup", { let m: HashMap<D, D, H> = [(k(1), v(1)), (k(1), v(2))].into_iter().collect(); print!("| "); drop(m); });
    t!("bdup", { let m: BTreeMap<D, D> = [(k(1), v(1)), (k(1), v(2))].into_iter().collect(); print!("| "); drop(m); });
    t!("bpop", { let mut m = bm(2); m.pop_first(); print!("; "); m.pop_last(); print!("| "); });
    t!("bsplit", { let mut m = bm(4); let o = m.split_off(&k(2)); print!("| "); drop(m); print!("; "); drop(o); });
    t!("sretain", { let mut s: HashSet<D, H> = [k(1)].into_iter().collect(); s.retain(|_| false); print!("| "); });
    t!("sinsert", { let mut s: HashSet<D, H> = [k(1)].into_iter().collect(); s.insert(k(1)); print!("; "); s.replace(k(1)); print!("| "); });
    t!("bsretain", { let mut s: BTreeSet<D> = [k(1), k(2)].into_iter().collect(); s.retain(|x| x.1 == 1); print!("; "); s.replace(k(1)); print!("; "); s.insert(k(1)); print!("| "); });
    t!("eq_clone", { let m = hm(1); let c = m.clone(); print!("{}| ", c == m); drop(m); print!("; "); });
    t!("vretain", { let mut a = vec![(k(1), v(1)), (k(2), v(2))]; a.retain(|x| x.0.1 == 2); print!("| "); });
    t!("vextract", { let mut a = vec![(k(1), v(1)), (k(2), v(2))]; let n = a.extract_if(.., |x| x.0.1 == 2).count(); print!("{n}| "); });
    t!("into_half", { let mut i = hm(1).into_iter(); let a = i.next(); print!("; "); drop(i); print!("; "); drop(a); });
    t!("binto_half", { let mut i = bm(4).into_iter(); i.next(); print!("; "); let b = i.next_back(); print!("; "); drop(i); print!("; "); drop(b); });
    t!("bkeys_half", { let mut i = bm(3).into_keys(); i.next(); print!("; "); drop(i); });
    t!("bvals_half", { let mut i = bm(3).into_values(); i.next(); print!("; "); drop(i); });
    t!("keys_half", { let mut i = hm(1).into_keys(); i.next(); print!("; "); drop(i); });
    t!("vals_half", { let mut i = hm(1).into_values(); i.next(); print!("; "); drop(i); });
    t!("keys_drop", { drop(hm(1).into_keys()); print!("; "); drop(hm(1).into_values()); });
    t!("bkeys_drop", { drop(bm(2).into_keys()); print!("; "); drop(bm(2).into_values()); });
    t!("drain_half", { let mut m = hm(1); let mut d = m.drain(); let a = d.next(); drop(d); print!("; "); drop(a); });
    t!("bextract_half", { let mut m = bm(4); let mut e = m.extract_if(.., |k, _| k.1 > 0); let a = e.next(); print!("; "); e.next(); print!("; "); drop(e); print!("; "); drop(a); print!("| "); });
    t!("sdrain", { let mut s: HashSet<D, H> = [k(1)].into_iter().collect(); s.drain(); print!("; "); s.insert(k(2)); s.clear(); print!("; "); s.insert(k(3)); s.take(&k(3)); print!("; "); s.insert(k(4)); s.remove(&k(4)); });
    t!("bsdup", { let s: BTreeSet<D> = [k(1), k(2), k(1)].into_iter().collect(); print!("; "); drop(s); });
    t!("bsdup2", { let s: BTreeSet<D> = [k(1), k(2), k(1)].into_iter().collect(); print!("; "); drop(s); });
    t!("bcollect", { let s: BTreeMap<D, D> = [(k(1), v(1)), (k(2), v(2)), (k(1), v(3)), (k(2), v(4)), (k(1), v(5))].into_iter().collect(); print!("; "); drop(s); });
    t!("bsappend", { let mut a: BTreeSet<D> = [k(1), k(2)].into_iter().collect(); let mut b: BTreeSet<D> = [k(2), k(3)].into_iter().collect(); a.append(&mut b); print!("; "); drop(a); });
    t!("bsextend", { let mut a: BTreeSet<D> = [k(1), k(2)].into_iter().collect(); a.extend([k(2), k(3)]); print!("; "); });
    t!("bappend2", { let mut m = bm(3); let mut o: BTreeMap<D, D> = [(k(1), v(7)), (k(2), v(8)), (k(5), v(9))].into_iter().collect(); m.append(&mut o); print!("| "); });
    t!("bmany", { let mut m = bm(30); m.retain(|x, _| x.1 % 3 == 0); print!("| "); m.extract_if(k(3)..k(20), |_, v| v.1 % 2 == 0).for_each(drop); print!("| "); });
    t!("bmanyhalf", { let mut i = bm(30).into_iter(); i.nth(4); print!("; "); i.nth_back(3); print!("| "); });
    t!("bkeep", { let mut m = bm(2); m.retain(|_, v| { *v = D("w", v.1); v.1 == 0 }); print!("| "); });
    t!("bentry", { let mut m = bm(1); { let e = m.entry(k(0)).insert_entry(v(5)); print!("; "); drop(e); } print!("; "); m.first_entry().unwrap().remove_entry(); print!("| "); });
    t!("dqretain", { let mut q: VecDeque<(D, D)> = [(k(1), v(1)), (k(2), v(2)), (k(3), v(3))].into_iter().collect(); q.retain(|x| x.0.1 == 2); print!("; "); });
    t!("heap", { let mut q: BinaryHeap<(D, D)> = [(k(1), v(1)), (k(2), v(2)), (k(3), v(3))].into_iter().collect(); q.retain(|x| x.0.1 == 2); print!("; "); q.pop(); print!("; "); });
    t!("llist", { let mut q: LinkedList<(D, D)> = [(k(1), v(1)), (k(2), v(2))].into_iter().collect(); q.pop_front(); print!("; "); q.clear(); print!("; "); });
    t!("vdedup", { let mut a = vec![(k(1), v(1)), (k(1), v(2)), (k(2), v(3))]; a.dedup_by(|a, b| a.0 == b.0); print!("; "); a.dedup_by_key(|a| a.0.1 > 0); print!("; "); });
    t!("vsplice", { let mut a = vec![(k(1), v(1)), (k(2), v(2))]; a.splice(0..1, [(k(5), v(5))]); print!("; "); a.truncate(1); print!("; "); a.swap_remove(0); print!("; "); });
    t!("unzip", { let (a, b): (Vec<D>, Vec<D>) = vec![(k(1), v(1)), (k(2), v(2))].into_iter().unzip(); print!("; "); drop(b); drop(a); });
    t!("filter", { let a: Vec<(D, D)> = vec![(k(1), v(1)), (k(2), v(2))].into_iter().filter(|x| x.0.1 == 2).collect(); print!("; "); drop(a); });
    t!("partition", { let (a, b): (HashMap<D, D, H>, HashMap<D, D, H>) = hm(1).into_iter().partition(|x| x.0.1 == 2); print!("; "); drop(a); drop(b); });
    t!("max", { let a = vec![(k(1), v(1)), (k(3), v(3)), (k(2), v(2))].into_iter().max(); print!("; "); drop(a); });
}
