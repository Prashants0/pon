// WRONG ACCEPT (E0600): an untyped integer literal cast to `*const T` / `*mut T`
// is inferred as `usize` in rustc, so `(-1) as *const i32` fails with E0600
// (cannot apply unary `-` to `usize`). Tovi passes `Exp::None` in
// `crates/tovi_front/src/check.rs:1938`, typing `-1` as `i32` and accepting it.
// Compare: rustc --edition 2024 rejects with E0600; tovi check / run accepts.
fn main() {
    let p = (-1) as *const i32;
    println!("{}", p as usize);
}
