// Kind: valid Rust refused (wrong diagnostic: `error[bad-cast]`)
// Severity: medium
// rustc --edition 2024 (debug and -O): accepts and prints `[1, 2] [3, 4] true` (exit 0).
// pon55: rejects path-qualified `as std::boxed::Box<[i32]>`, `as std::rc::Rc<[i32]>`, and
// `as std::rc::Weak<[i32]>` with `error[bad-cast]: \`as\` only converts to numbers, bool and char`.
// Source: crates/pon_front/src/parse.rs:793 (`leads` only checks if the first token after `as` is
// `Box`, `Rc`, or `Weak`, failing on module-qualified paths like `std::rc::Weak<...>`).
fn main() {
    let b = Box::new([1i32, 2]) as std::boxed::Box<[i32]>;
    let r = std::rc::Rc::new([3i32, 4]) as std::rc::Rc<[i32]>;
    let w = std::rc::Rc::downgrade(&std::rc::Rc::new([5i32, 6])) as std::rc::Weak<[i32]>;
    println!("{b:?} {r:?} {}", w.upgrade().is_none());
}
