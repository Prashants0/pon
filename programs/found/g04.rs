// Rust 2024 rejects the default with arithmetic_overflow in both modes.
// Tovi cfb9d5e accepts it when no implementation needs the default.
trait T { const C: u8 = 255 + 1; }
fn main() {}
