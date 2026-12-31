// rustc --edition=2024 (debug and -O): refuses with E0597 (`local` does not live long enough).
// Tovi (debug and --release): accepts, stores a dangling `&str` into `Slot<'static>`, reads freed memory,
// and crashes with SIGSEGV (signal 11) under Guard Malloc.
// Place: crates/tovi_front/src/flow/generic.rs:285 (`proven` ignores trait type-param lifetimes on `dyn`).
trait Sink<X> { fn put(&mut self, x: X); }
struct Slot<'a>(&'a str);
impl<'a> Sink<&'a str> for Slot<'a> { fn put(&mut self, x: &'a str) { self.0 = x; } }
fn main() {
    let mut slot: Slot<'static> = Slot("ok");
    {
        let local = String::from("dangling");
        let d: &mut dyn Sink<&str> = &mut slot;
        d.put(&local);
    }
    println!("{}", slot.0);
}
