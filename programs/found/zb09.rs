// Kind: valid Rust refused (wrong diagnostic: `error[endless-types]` instead of `error[unsupported]`)
// Severity: medium
// rustc --edition 2024 (debug and -O): accepts and prints `5 5` (exit 0).
// pon55: fails with `error[endless-types]: \`a function of the library\` needs itself again for ever
// larger types` on both `Box::<str>::as_mut` and `Option::<Box<str>>::as_deref_mut`.
// Source: crates/pon_front/src/std.pon (`Box::<T>::as_mut` / `Option::as_deref_mut` instantiate
// unsupported `&mut str`, triggering a bogus endless-types diagnostic instead of `unsupported`).
fn main() {
    let mut b: Box<str> = Box::from("hello");
    let r = b.as_mut();
    let mut o: Option<Box<str>> = Some(Box::from("world"));
    println!("{} {}", r.len(), o.as_deref_mut().unwrap().len());
}
