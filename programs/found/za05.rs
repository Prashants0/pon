// MEDIUM: Valid Rust refused with error[use-after-move].
// Coercing `x: &mut i32` to `*mut i32` or `*const i32` moves `x` instead of reborrowing it,
// because flow.rs:810 evaluates K::Raw(PTR_CAST)'s operand with self.value() rather than look_at().
// Run: S/tmpq/at/cmp.sh TOVI za05.rs
fn f(x: &mut i32) -> (i32, i32, i32) {
    let p: *mut i32 = x;
    let q: *const i32 = x;
    let a = *x;
    unsafe { *p = 50; }
    let b = *x;
    *x = 70;
    let c = unsafe { *q };
    (a, b, c)
}
fn main() {
    let mut n = 10;
    let (a, b, c) = f(&mut n);
    println!("{a} {b} {c} {n}");
}
