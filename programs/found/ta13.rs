// REFUSED VALID RUST (common in AI-generated tests): `#[cfg(not(test))]` paired with `#[cfg(test)]` is refused
// with `error[unsupported]`. (Likewise `#[cfg(all(test))]`, `#[cfg(test)]` on fields/statements, and
// `#[repr(transparent)]` with a zero-sized field like `[u8; 0]` or a unit struct.)
// rustc --edition 2024: compiles and prints `1`. tovi36: error[unsupported].
// See: tovi check ta13.rs   vs   rustc --edition 2024 ta13.rs -o r && ./r
#[cfg(not(test))]
fn f() -> i32 { 1 }

#[cfg(test)]
fn f() -> i32 { 2 }

fn main() {
    println!("{}", f());
}
