// WRONG ACCEPT. rustc rejects each expression under unconditional_panic. Tovi builds and panics at runtime.
// Place: 128-bit division and remainder checks in lower/wide.rs only trap at runtime.
fn main() {
    println!("{:?}", i128::MIN / -1);
    println!("{:?}", i128::MIN % -1);
    println!("{:?}", 1u128 / 0);
    println!("{:?}", 1u128 % 0);
}
