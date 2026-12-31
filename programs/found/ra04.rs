// HIGH (wrong accept): Flow::lasting returns early when named.is_empty(), and Flow::well_formed skips run.len() < 2,
// so T: 'static bounds on structs/enums without lifetime parameters are never enforced.
// rustc --edition 2024 refuses (E0597). tovi36 accepts and prints "hello".
struct S<T: 'static>(T);
fn main() {
    let s = String::from("hello");
    let x: S<&str> = S(s.as_str());
    println!("{}", x.0);
}
