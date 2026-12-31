// LOW (valid Rust refused): Higher-ranked `Box<dyn Fn(&str) -> &str>` cannot coerce to concrete `Box<dyn Fn(&'a str) -> &'a str + 'a>`.
// rustc --edition 2024 accepts. tovi36 refuses with error[type-mismatch].
fn ok<'a>(f: Box<dyn Fn(&str) -> &str>) -> Box<dyn Fn(&'a str) -> &'a str + 'a> { f }
fn main() {
    let f: Box<dyn Fn(&str) -> &str> = Box::new(|s: &str| &s[1..]);
    let s = String::from("hello");
    let g = ok(f);
    println!("{}", g(&s));
}
