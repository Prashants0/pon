// HIGH (wrong accept): Written lifetimes in named-field struct literal turbofish (`W::<&'static str> { x: ... }`)
// are not recorded in Checked::says and are silently ignored.
// rustc --edition 2024 refuses (E0597). tovi36 accepts and prints "hi".
struct W<T> { x: T }
fn main() {
    let s = String::from("hi");
    let w = W::<&'static str> { x: s.as_str() };
    println!("{}", w.x);
}
