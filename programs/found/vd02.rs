// DOUBLE FREE, debug and --release, pon-threads2 927946c4, safe code. A comparison in a sort panics while one element is held outside of the vector: that place is
// not filled again, so one element is there twice and another is lost. rustc: "5 different" (all elements are always still there); Pon: "4 different", and the
// two equal Strings are freed twice (Rc: written after it was freed). sort_by, sort_by_key, sort_unstable_by(_key), from about 4 elements; not sort_by_cached_key.
// For numbers it is only a wrong value. The memory guard of pon_fuzz shows it.
struct H(Vec<String>);
impl Drop for H { fn drop(&mut self) { let mut a = self.0.clone(); a.sort(); a.dedup(); println!("{} different", a.len()); } }
fn main() {
    let mut h = H(["c", "d", "a", "b", "e"].iter().map(|x| format!("{x} a text that is long enough")).collect());
    let mut n = 0;
    h.0.sort_by(|a, b| { n += 1; if n == 5 { panic!("in cmp") } a.cmp(b) });
}
