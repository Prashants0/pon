// rustc --edition=2024 (debug and -O): refuses (`lifetime may not live long enough`; `Box<dyn T>` defaults to `'static`).
// Tovi (debug and --release): accepts and prints `5` (same for `let f: fn(&str) -> Box<dyn T> = mk;`).
// Place: crates/tovi_front/src/written.rs:502 (sets `ANON` when `lx.open` inside nested `Fn`/`fn`) and types.rs:1129 (`filled`).
trait T { fn v(&self) -> usize; }
struct Ref<'a>(&'a str);
impl<'a> T for Ref<'a> { fn v(&self) -> usize { self.0.len() } }
fn main() {
    let f: Box<dyn Fn(&str) -> Box<dyn T>> = Box::new(|s| Box::new(Ref(s)));
    println!("{}", f("hello").v());
}
