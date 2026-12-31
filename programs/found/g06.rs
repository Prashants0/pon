// Both reject this. Tovi cfb9d5e says expected X, found X.
// Rust 2024 distinguishes a::X from b::X.
mod a { pub struct X; }
mod b { pub struct X; }
fn main() { let x: a::X = b::X; }
