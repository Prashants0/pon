// Rust 2024 prints ba. Tovi cfb9d5e reports conflicting-impls in both modes.
// tovi_front/src/scan.rs around 698 forms the same key for both impls.
mod a { pub struct X; }
mod b { pub struct X; }
impl Drop for a::X { fn drop(&mut self) { print!("a"); } }
impl Drop for b::X { fn drop(&mut self) { print!("b"); } }
fn main() { let _x = a::X; let _y = b::X; }
