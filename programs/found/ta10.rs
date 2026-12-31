// REFUSED VALID RUST (common in AI-generated code): a doc comment or `#[allow(unused_macros)]` before `macro_rules!`
// at the end of a file is left dangling when `macros.rs` erases `macro_rules!`, failing with `error[expected-item]`.
// rustc --edition 2024: compiles and prints `ok`. tovi36: error[expected-item]: expected an item after this.
// See: tovi check ta10.rs   vs   rustc --edition 2024 ta10.rs -o r && ./r
fn main() {
    println!("ok");
}

/// Helper macro.
#[allow(unused_macros)]
macro_rules! m {
    () => { 1 };
}
