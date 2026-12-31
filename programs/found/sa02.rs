// WRONG RESULT, both modes. Tovi prints 1069547522, rustc 1069547521. Product halfway, tiny negative addend.
// Place: std.tovi f32::mul_add uses f64 fma followed by a second rounding to f32.
fn main() {
    println!("{}", 1.5f32.mul_add(f32::from_bits(1065353217), -1e-30).to_bits());
}
