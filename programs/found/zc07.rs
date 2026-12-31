// WRONG REFUSE: casting a diverging (`!`) expression such as `loop {}`, `break`,
// or `panic!()` to a raw pointer fails with `bad-cast` because `to_pointer` in
// `crates/tovi_front/src/check.rs:2017` checks `from != ERR` without `from != NEVER`
// (unlike `cast_types` at line 2029).
// Compare: rustc --edition 2024 accepts (prints `0`); tovi refuses.
fn f(b: bool) -> *const i32 {
    if b { return 0 as *const i32; }
    (loop {}) as *const i32
}
fn main() {
    println!("{}", f(true) as usize);
}
