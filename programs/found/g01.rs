// Rust 2024 prints 321 in both modes. Tovi cfb9d5e prints 213 in both.
// tovi_front/src/lib.rs around 758 unpacks patterns after all ordinary parameters.
struct D(i32);
impl Drop for D {
    fn drop(&mut self) { print!("{}", self.0); }
}
fn f((a, b): (D, D), c: D) {}
fn main() { f((D(1), D(2)), D(3)); }
