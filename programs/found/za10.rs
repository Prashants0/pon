// HIGH: Wrong accept (E0502 borrow-checker soundness bug, pure safe Rust with no `unsafe` block).
// Coercing `x: &mut i32` to `*mut i32` (or `x as *mut i32`) requires a mutable reborrow of `*x`,
// so it must conflict with an active shared borrow `r = &*x`.
// crates/tovi_front/src/flow.rs:867-869 uses `self.copy(&place, from, at)` (read-only access on `x`)
// instead of checking a mutable reborrow of `*x` when converting to `*mut T`.
// rustc --edition 2024 refuses both functions with E0502; Tovi accepts both.
// Run: S/tmpq/at/cmp.sh TOVI za10.rs
fn bad_coerce(x: &mut i32) {
    let r = &*x;
    let p: *mut i32 = x;
    println!("{r} {}", p.is_null());
}
fn bad_as(x: &mut i32) {
    let r = &*x;
    let p = x as *mut i32;
    println!("{r} {}", p.is_null());
}
fn main() {
    let mut a = 1;
    bad_coerce(&mut a);
    bad_as(&mut a);
}
