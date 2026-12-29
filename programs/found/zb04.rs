// Kind: wrong accept
// Severity: high (accepts invalid Rust in `let`, `fn`, `for`, and closure bindings and runs it)
// rustc --edition 2024: refuses with E0005 (refutable pattern in local binding / function argument /
// `for` loop binding / closure argument).
// pon55: accepts and executes all four without error.
// Source: crates/pon_front/src/check/choice.rs (`is_variable` unifies `ty` with `w.ty` for plain
// imported enum variants and returns `false` without checking irrefutability).
enum E {
    V,
    W,
}
use E::V;

fn take(V: E) {
    println!("fn ok");
}

fn main() {
    let V = E::W;
    take(E::W);
    for V in [E::V, E::W] {
        println!("for ok");
    }
    let f = |V: E| println!("closure ok");
    f(E::W);
}
