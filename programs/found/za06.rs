// MEDIUM: Valid Rust refused — std::ptr::eq rejects raw pointers (*const T / *mut T) and leaks internal type name.
// crates/tovi_front/src/std.tovi:723 defines ptr_eq<T: ?Sized>(a: &T, b: &T) instead of accepting raw pointers.
// Tovi reports: error[type-mismatch]: expected `&unknown`, found `RawConst<i32>`.
// Run: S/tmpq/at/cmp.sh TOVI za06.rs
fn main() {
    let mut x = 5;
    let p: *const i32 = &x;
    let q: *mut i32 = &mut x;
    println!("{} {}", std::ptr::eq(p, p), std::ptr::eq(q, q));
}
