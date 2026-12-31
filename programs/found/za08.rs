// LOW: Valid Rust refused — `unsafe { ... }` match arm without trailing comma fails with syntax error.
// crates/tovi_front/src/parse/pattern.rs:351 omits `unsafe` from `blocky` (unlike parse.rs:640 for statements).
// Run: S/tmpq/at/cmp.sh TOVI za08.rs
fn main() {
    let x = 3;
    let p: *const i32 = &x;
    let v = match 1 {
        1 => unsafe { *p }
        _ => 0,
    };
    println!("{v}");
}
