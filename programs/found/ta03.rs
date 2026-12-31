// WRONG ACCEPT: `#[cfg(test)] macro_rules! m` is expanded in non-test `main()`, and the dangling `#[cfg(test)]`
// is left attached to the following `#[test] fn t()`.
// rustc --edition 2024 refuses: error: cannot find macro `m` in this scope.
// tovi36 check & build accept and print `42` (debug and --release).
// See: tovi check ta03.rs   vs   rustc --edition 2024 ta03.rs
#[cfg(test)]
macro_rules! m {
    () => { 42 };
}

#[test]
fn t() {
    assert_eq!(m!(), 42);
}

fn main() {
    println!("{}", m!());
}
