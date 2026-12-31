// REFUSED VALID RUST (attribute bleed from `macro_rules!`): `macros.rs` erases `macro_rules! m` without its
// preceding `#[cfg(test)]`, leaving `#[cfg(test)]` attached to `fn helper()`. Tovi then refuses `main()` calling
// `helper()` with `error[only-for-tests]`. (Same bleed with `#[should_panic] macro_rules! m` before `#[test] fn t`
// turns a passing test into a failure in `tovi test`.)
// rustc --edition 2024: compiles and prints `1`. tovi36: error[only-for-tests].
// See: tovi build --no-daemon ta09.rs -o p   vs   rustc --edition 2024 ta09.rs -o r && ./r
#[cfg(test)]
macro_rules! m {
    () => { 42 };
}

fn helper() -> i32 { 1 }

fn main() {
    println!("{}", helper());
}
