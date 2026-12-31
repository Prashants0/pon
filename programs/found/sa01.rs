// WRONG RESULT, both modes. Tovi prints 1065353216, rustc 1065353217. Decimal just above a halfway point.
// Place: library.tovi parse_f32 rounds to f64 before f32. Compare the same literal with an f32 suffix.
fn main() {
    println!("{}", "1.00000005960464477539062501".parse::<f32>().unwrap().to_bits());
}
