// Kind: wrong accept (lifetime soundness)
// Severity: high (accepts invalid Rust violating `T: 'static` on impl/trait associated constants)
// rustc --edition 2024: refuses both `A::<&'a str>::N` and `<S as Tr<&'a str>>::N` with
// `error: lifetime may not live long enough` (requires `'a: 'static`).
// tovi55: accepts and prints `1 1`.
// Source: crates/tovi_front/src/check.rs (`constant_of` only pushes to `self.c.named` when
// `self.tt.holds(&self.tt.vars, t)` is true; when the constant's own type `t` is `usize`, no
// lifetime bounds on the enclosing `impl<T: 'static>` or `trait Tr<T: 'static>` are checked in flow).
struct A<T>(T);
impl<T: 'static> A<T> {
    const N: usize = 1;
}

trait Tr<T: 'static> {
    const N: usize = 1;
}
struct S;
impl<T: 'static> Tr<T> for S {}

fn f<'a>(_s: &'a str) -> (usize, usize) {
    (A::<&'a str>::N, <S as Tr<&'a str>>::N)
}

fn main() {
    let local = String::from("short");
    let (a, b) = f(&local);
    println!("{a} {b}");
}
