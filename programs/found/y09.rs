// rustc --edition=2024 (debug and -O): prints `true`.
// Tovi (debug and --release): exit 1, `error[type-mismatch]: expected \`&unknown\`, found \`&mut integer\`` (also `&mut [i32]`, `&mut dyn T`).
// Place: crates/tovi_front/src/std.tovi:580 (`ptr_eq<T: ?Sized>(&T, &T)`) and check.rs:2696 (no `&mut`->`&` coercion before `T` settles, leaks `unknown`).
use std::ptr;
fn main() {
    let mut a = 1;
    println!("{}", ptr::eq(&mut a, &mut a));
}
