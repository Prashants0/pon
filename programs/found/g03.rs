// Rust 2024 prints 021. Tovi cfb9d5e reports not-copy in both modes.
// tovi_front/src/check.rs around 2123 asks for Copy even with zero or one element.
struct D(i32);
impl Drop for D {
    fn drop(&mut self) { print!("{}", self.0); }
}
fn main() {
    let _a = [D(0); 0];
    let _b = [D(1); 1];
    print!("2");
}
