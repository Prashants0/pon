// MEDIUM: Valid Rust refused — common thin raw-pointer `as` casts fail with error[bad-cast].
// 0 as *const i32 (untyped integer literal), 0u64 as *const i32, p as u64, p as isize, p as _ (to usize),
// and closure-inferred `|x| x as *const i32` are all rejected by check.rs:1866/1905/589.
// Run: S/tmpq/at/cmp.sh TOVI za07.rs
fn main() {
    let p0 = 0 as *const i32;
    let p1 = 0u64 as *const i32;
    let x = 7i32;
    let p: *const i32 = &x;
    let a: usize = p as _;
    let b = p as u64;
    let c = p as isize;
    let f = |r| r as *const i32;
    println!("{} {} {} {} {} {}", p0.is_null(), p1.is_null(), a == p.addr(), b != 0, c != 0, unsafe { *f(&x) });
}
