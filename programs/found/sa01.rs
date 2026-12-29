// WRONG RESULT, both modes. Pon prints 1065353216, rustc 1065353217. Decimal just above a halfway point.
// Place: library.pon parse_f32 rounds to f64 before f32. Compare the same literal with an f32 suffix.
fn main() {
    println!("{}", "1.00000005960464477539062501".parse::<f32>().unwrap().to_bits());
}
