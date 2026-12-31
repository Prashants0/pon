// WRONG REFUSE: `told(a, b)` in `crates/tovi_front/src/check.rs:354-374` only
// clears `cast_to` on struct/def children, never when `unify` is called directly
// on the element type variable itself (e.g., `*mut _` -> `*const i32` coercion,
// `unsafe { *p }`, `std::ptr::eq`, or a generic call unifying `T`). Calling a
// method on `p` afterwards is wrongly refused as `unsupported`.
// Compare: rustc --edition 2024 accepts (prints `true true 2 false`); tovi refuses.
fn main() {
    let p = 0 as *mut _;
    let q: *const i32 = p;
    let mut x = 1i32;
    let r = (&mut x as *mut i32) as *mut _;
    unsafe { *r = 2i32; }
    println!("{} {} {} {}", p.is_null(), q.is_null(), x, r.is_null());
}
