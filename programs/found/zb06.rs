// Kind: crash (internal compiler error)
// Severity: high (ICE on valid Rust using `Rc<str>`)
// rustc --edition 2024 (debug and -O): accepts and prints `Some("hello")` and `Some(5)` (exit 0).
// pon55 (debug and --release): fails with `error[internal-error]: internal compiler error: \`main\`
// failed without an error: the type \`&mut str\` is not known: \`&mut str\` is not supported; use \`&mut String\``.
// Source: crates/pon_front/src/shared.pon (`Rc::<T>::get_mut` returns `Option<&mut T>`; passing the
// resulting `Option<&mut str>` to `Debug::fmt` or `Option::map` triggers an ICE instead of `unsupported`).
use std::rc::Rc;

fn main() {
    let mut r: Rc<str> = Rc::from("hello");
    println!("{:?}", Rc::get_mut(&mut r));
    println!("{:?}", Rc::get_mut(&mut r).map(|s| s.len()));
}
