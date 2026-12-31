// rustc --edition=2024 (debug and -O): prints `28`.
// Tovi (debug and --release): exit 1, `error[internal-error]: internal compiler error: \`main\` failed without an error`.
// Place: crates/tovi_front/src/object.rs:22 (returns early for `dyn Fn*` without checking parameter registers)
// and crates/tovi_front/src/lower/object.rs:41 (`fits_in(..., ROOM - 2)?` returns `None`).
fn main() {
    let f: Box<dyn FnOnce(i64, i64, i64, i64, i64, i64, i64) -> i64> =
        Box::new(|a, b, c, d, e, g, h| a + b + c + d + e + g + h);
    println!("{}", f(1, 2, 3, 4, 5, 6, 7));
}
