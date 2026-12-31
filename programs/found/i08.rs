// rustc --edition=2024 (debug and -O): exits 0, prints `ok`.
// Tovi (debug and --release): exit 1, `error[borrowed-too-short]: \`h\` does not live long enough`
// (links `dyn Give<&'static str>`'s object lifetime to `&h`'s local borrow lifetime in `let d: &dyn ...`, forcing `&h` to be `'static`).
// Place: crates/tovi_front/src/written.rs:504 and crates/tovi_front/src/flow/regions.rs:160.
trait Give<X> { fn get(&self) -> X; }
struct Hold<'a>(&'a str);
impl<'a> Give<&'a str> for Hold<'a> { fn get(&self) -> &'a str { self.0 } }
fn keep<'a>(x: &'a (dyn Give<&'static str> + 'static)) -> &'a (dyn Give<&'static str> + 'static) { x }
fn main() {
    let h = Hold("ok");
    let d: &dyn Give<&'static str> = &h;
    println!("{}", keep(d).get());
}
