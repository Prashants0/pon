// WRONG ACCEPT: non-test inherent `impl S` on a `#[cfg(test)]` struct (or enum) whose methods do not take `self`
// (or an empty `impl S {}` or associated `const`) is accepted by Tovi, because inherent `impl` blocks have no `Item`
// and methods without `Self` do not record `S` in `uses`.
// rustc --edition 2024 refuses: error[E0425]: cannot find type `S` in this scope.
// tovi36 check & build accept.
// See: tovi check ta05.rs   vs   rustc --edition 2024 ta05.rs
#[cfg(test)]
struct S;

impl S {
    fn f() -> i32 { 1 }
}

fn main() {}

#[test]
fn t() {
    assert_eq!(S::f(), 1);
}
