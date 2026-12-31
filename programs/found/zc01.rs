// WRONG ACCEPT (E0502): casting `&mut [T; N]` to element pointer `*const T`
// requires a mutable reborrow of `*m` in rustc (going through `*mut T`), so an
// active shared borrow `&m[0]` must conflict. Tovi passes `mutable = false` to
// `lend_raw` in `crates/tovi_front/src/check.rs:2014`, allowing it.
// Compare: rustc --edition 2024 rejects with E0502; tovi check / run accepts.
fn main() {
    let mut a = [1i32, 2];
    let m = &mut a;
    let r = &m[0];
    let p = m as *const i32;
    println!("{} {}", *r, unsafe { *p });
}
