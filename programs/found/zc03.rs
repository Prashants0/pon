// WRONG ACCEPT (E0282): method call via auto-deref (`(&p).is_null()`,
// `(&mut p).is_null()`, `Box::new(p).is_null()`) on a pointer from `as *mut _`
// before its type is annotated bypasses the `cast_to` check in
// `crates/tovi_front/src/check/call.rs:848`, which only checks `raw_pointer(t)`
// before auto-deref.
// Compare: rustc --edition 2024 rejects with E0282; tovi check / run accepts.
fn main() {
    let p = 0 as *mut _;
    let _ = (&p).is_null();
    let _: *mut i32 = p;
}
