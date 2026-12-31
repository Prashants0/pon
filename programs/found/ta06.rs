// WRONG ACCEPT: `let` bindings shadowing a tuple struct, unit struct, or `use`-imported unit enum variant
// are accepted by Tovi (printing `X(2)` or `3`), whereas rustc --edition 2024 refuses with E0530 / E0308.
// Also reproduces for top-level `struct S(i32); fn main() { let S = 3; }`, `struct S; fn main() { let S = 3; }`,
// and `enum E { A } fn main() { use E::A; let A = 3; }`.
// See: tovi check ta06.rs   vs   rustc --edition 2024 ta06.rs
fn main() {
    #[derive(Debug)]
    struct X(i32);
    let X = |v: i32| v + 10;
    println!("{:?}", X(2));
}
