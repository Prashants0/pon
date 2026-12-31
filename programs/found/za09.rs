// LOW: Valid Rust refused — raw pointers lack Debug (breaking assert_eq!(p, q) and {:?}) and PartialOrd/Ord (<),
// and diagnostics leak the internal names `RawConst<T>` / `RawMut<T>` instead of `*const T` / `*mut T`.
// Run: S/tmpq/at/cmp.sh TOVI za09.rs
fn main() {
    let a = [1i32, 2];
    let p: *const i32 = &a[0];
    let q: *const i32 = &a[1];
    assert_eq!(p, p);
    println!("{}", p < q);
}
