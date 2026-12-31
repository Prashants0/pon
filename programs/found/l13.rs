// c: the compiler panics: "internal compiler error: panicked at crates/tovi_front/src/check/choice.rs:47:47: index out of bounds: the len is 0 but the index is 1".
// An unknown method (a typing error, or after a rename), then `.take()`, then a pattern `Some(..)`; the only message, exit 2, no line.
// rustc 1.100.1: refuses: error[E0599]: no method named `other` found for struct `S`
struct S { w: u16 }
fn main() {
    let s = S { w: 3 };
    if let Some(k) = s.other().take() { println!("{} {}", k, s.w); }
}
