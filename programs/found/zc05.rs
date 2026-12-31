// WRONG REFUSE: companion to zc02. Because `crates/tovi_front/src/check.rs:1938`
// checks the operand of `as *const T` with `Exp::None` instead of `Exp::Cast(USIZE)`,
// untyped integer literals larger than `i32::MAX` (including in `const`) fail
// with `literal-out-of-range: this number does not fit in 'i32'`.
// Compare: rustc --edition 2024 accepts (prints `4294967296`); tovi refuses.
fn main() {
    let p = 0x1_0000_0000 as *const i32;
    println!("{}", p as usize);
}
