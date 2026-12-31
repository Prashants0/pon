// rustc --edition=2024 (debug and -O): prints `true`.
// Tovi (debug and --release): exit 1, `error[borrowed-too-short]: this is borrowed from \`self\`, but a \`'static\` reference must last for ever`.
// Place: crates/tovi_front/src/written.rs:502 and flow/regions.rs:160 (`Self` in `impl .. for dyn Key` keeps `LINK`,
// so `&self` binds `dyn Key` to `&self`'s lifetime instead of `'static`).
use std::cmp::Ordering;
trait Key { fn k(&self) -> i32; }
struct A(i32);
impl Key for A { fn k(&self) -> i32 { self.0 } }
impl PartialEq for dyn Key { fn eq(&self, o: &Self) -> bool { self.k() == o.k() } }
impl Eq for dyn Key {}
impl PartialOrd for dyn Key { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
impl Ord for dyn Key { fn cmp(&self, o: &Self) -> Ordering { self.k().cmp(&o.k()) } }
fn main() {
    let a: Box<dyn Key> = Box::new(A(1));
    let b: Box<dyn Key> = Box::new(A(2));
    println!("{}", *a < *b);
}
