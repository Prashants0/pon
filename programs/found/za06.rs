// MEDIUM: Valid Rust refused — std::ptr::eq rejects raw pointers (*const T / *mut T) and leaks internal type name.
// crates/pon_front/src/std.pon:723 defines ptr_eq<T: ?Sized>(a: &T, b: &T) instead of accepting raw pointers.
// Pon reports: error[type-mismatch]: expected `&unknown`, found `RawConst<i32>`.
// Run: S/tmpq/at/cmp.sh PON za06.rs
fn main() {
    let mut x = 5;
    let p: *const i32 = &x;
    let q: *mut i32 = &mut x;
    println!("{} {}", std::ptr::eq(p, p), std::ptr::eq(q, q));
}
