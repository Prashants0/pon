// rustc --edition=2024 (debug and -O): refuses with E0597 (`local` does not live long enough).
// Tovi (debug and --release): accepts, reads freed String memory (prints garbage `\x05\x00\x00\x00`),
// and crashes with SIGSEGV (signal 11) under Guard Malloc.
// Same UAF occurs with `Box<dyn Give<&str> + '_>`, supertrait `dyn Sub<&str>`, and generic `T: Give<X> + ?Sized`.
// Place: crates/tovi_front/src/flow/generic.rs:285 (`proven` has no branch for `dyn` objects from `traits.rs:387`).
trait Give<X> { fn get(&self) -> X; }
struct Hold<'a>(&'a str);
impl<'a> Give<&'a str> for Hold<'a> { fn get(&self) -> &'a str { self.0 } }
fn main() {
    let out: &str;
    {
        let local = String::from("gone");
        let h = Hold(&local);
        let d: &dyn Give<&str> = &h;
        out = d.get();
    }
    println!("{out}");
}
