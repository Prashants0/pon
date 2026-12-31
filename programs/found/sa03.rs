// WRONG RESULT, both modes. Tovi prints 1113927392, rustc 1113927393. Also 3921 differences in a 5000-input sample.
// Place: std.tovi f32::to_degrees divides by an already rounded f32 PI.
fn main() {
    println!("{}", 1.0f32.to_degrees().to_bits());
}
