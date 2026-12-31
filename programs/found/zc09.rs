// WRONG REFUSE: `assert_eq!(pc, &x)` (and `assert_ne!`) where `pc: *const i32`
// fails with `cannot compare '*const i32' with '&i32'`, even though `pc == &x`
// and `assert_eq!(pc, pm)` work. In `crates/tovi_front/src/check.rs:1762-1778`,
// `comparison` strips one `&` from `assert_eq!`'s operands without coercing the
// reference RHS to a matching raw pointer.
// Compare: rustc --edition 2024 accepts (prints `ok`); tovi refuses.
fn main() {
    let x = 1i32;
    let pc: *const i32 = &x;
    assert_eq!(pc, &x);
    println!("ok");
}
