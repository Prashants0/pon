// rustc --edition=2024 (debug and -O): refuses (`error: lifetime may not live long enough`; invariant behind `&mut`).
// Tovi (debug and --release): accepts and prints `1`.
// Place: crates/tovi_front/src/flow/regions.rs:103 (`life = 1` relaxes `dyn`'s lifetime even when `both` is true).
trait T { fn v(&self) -> i32; }
struct S(i32);
impl T for S { fn v(&self) -> i32 { self.0 } }
fn shorten<'a, 'b, 'c>(x: &'a mut &'b mut (dyn T + 'static)) -> &'a mut &'b mut (dyn T + 'c) { x }
fn main() {
    let mut s = S(1);
    let mut r: &mut (dyn T + 'static) = &mut s;
    println!("{}", shorten(&mut r).v());
}
