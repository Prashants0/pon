// LOW (needless refusal, new: 8252fdf0 accepts): an array length inside a function; rustc prints 3. The same as the value of a `const` is accepted.
const fn z() -> bool { true }
fn main() {
    let a = [0u8; if z() { 3 } else { 1 / 0 }];
    println!("{}", a.len());
}
