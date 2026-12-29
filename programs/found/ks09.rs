// rustc -O: compiles and prints "44" (debug: E0080); Pon --release: error[constant-overflow] (debug: same error).
const fn add(a: u8, b: u8) -> u8 { a + b }
const X: u8 = add(200, 100);
fn main() { println!("{}", X); }
