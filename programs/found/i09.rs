// rustc --edition=2024 (debug and -O): exits 0, prints `true`.
// Tovi (debug and --release): exit 1, `error[type-mismatch]: expected \`&i32\`, found \`unknown\``
// (leaks internal `unknown` type when `std::ptr::eq` is used as a function value instead of called directly).
// Place: crates/tovi_front/src/check/call.rs:545 (`self.pointers` special case in `pass_types` does not handle `function_value` wrapper).
use std::ptr;
fn main() {
    let mut a = 1;
    let f = ptr::eq::<i32>;
    println!("{}", f(&mut a, &mut a));
}
